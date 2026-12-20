# Run outside the installation. Directory.Move fails on an occupied destination;
# never recursively copy, merge, delete, or overwrite either installation.
$ErrorActionPreference = 'Stop'
$source = $env:AV_INSTALL_SOURCE
$target = $env:AV_INSTALL_TARGET
$owner = [int]$env:AV_INSTALL_PID
$old = $env:AV_INSTALL_OLD
$new = $env:AV_INSTALL_NEW
$backup = [IO.Path]::Combine([IO.Path]::GetDirectoryName($source), 'previous')
Remove-Item Env:AV_INSTALL_SOURCE,Env:AV_INSTALL_TARGET,Env:AV_INSTALL_PID,Env:AV_INSTALL_OLD,Env:AV_INSTALL_NEW
function Start-Installed([string]$folder) {
    $exe = [IO.Path]::Combine($folder, 'assetvault.exe')
    Start-Process -FilePath $exe -WorkingDirectory $folder -ErrorAction Stop
}
function Check-Package([string]$folder, [string]$inventory) {
    # Only Rust constructs the inventory. Its fixed ASCII names cannot contain
    # the delimiters. Never evaluate names as commands or wildcard patterns.
    if (!$inventory -or ![IO.Directory]::Exists($folder) -or
        ([IO.File]::GetAttributes($folder) -band [IO.FileAttributes]::ReparsePoint)) { throw 'Invalid package' }
    $pending = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($row in $inventory.Split(';')) {
        if (!$pending.Add($row)) { throw 'Duplicate inventory entry' }
    }
    $directories = [Collections.Generic.Stack[string]]::new()
    $directories.Push('')
    while ($directories.Count) {
        $prefix = $directories.Pop()
        $dir = [IO.Path]::Combine($folder, $prefix)
        foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($dir)) {
            $relative = $prefix + [IO.Path]::GetFileName($entry)
            $attributes = [IO.File]::GetAttributes($entry)
            if ($attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected entry' }
            if ($attributes -band [IO.FileAttributes]::Directory) {
                if ($relative -cnotin 'faces','tags','faces/licenses','tags/licenses') { throw 'Mixed-use folder' }
                $directories.Push($relative + '/')
            } else {
                $file = [IO.FileInfo]::new($entry)
                $row = $relative + '|' + $file.Length + '|' + $file.LastWriteTimeUtc.Ticks
                if (!$pending.Remove($row)) { throw 'Unexpected or changed package file' }
            }
        }
    }
    if ($pending.Count) { throw 'Incomplete package' }
}
$process = Get-Process -Id $owner -ErrorAction SilentlyContinue
if ($process -and !$process.WaitForExit(120000)) { exit 1 }
Check-Package $target $old
Check-Package $source $new
[IO.Directory]::Move($target, $backup)
$published = $false
try {
    Check-Package $backup $old
    [IO.Directory]::Move($source, $target)
    $published = $true
    Check-Package $target $new
    Start-Installed $target
} catch {
    # Do not move a changed replacement or launch an unrecognised backup.
    # If restoration is blocked, leave previous intact for manual recovery.
    if ($published) {
        Check-Package $target $new
        [IO.Directory]::Move($target, $source)
    }
    Check-Package $backup $old
    [IO.Directory]::Move($backup, $target)
    Start-Installed $target
    exit 1
}
