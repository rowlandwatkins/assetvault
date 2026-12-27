# Run only on a clean disposable Windows x64 runner, as an administrator.
param(
    [Parameter(Mandatory)][string] $Msi,
    [Parameter(Mandatory)][string] $Payload,
    [Parameter(Mandatory)][string] $LogDirectory
)

$ErrorActionPreference = 'Stop'
$Msi = (Resolve-Path -LiteralPath $Msi).Path
$Payload = (Resolve-Path -LiteralPath $Payload).Path
$Logs = (New-Item -ItemType Directory -Force -Path $LogDirectory).FullName
$Install = Join-Path $env:ProgramFiles 'PrismVault'
$Shortcut = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'PrismVault.lnk'
$Marker = 'assetvault-msi.txt'
if ((Test-Path -LiteralPath $Install) -or (Test-Path -LiteralPath $Shortcut)) {
    throw 'MSI rehearsal needs a clean runner with no existing PrismVault installation.'
}

function Invoke-Installer([string] $Operation, [string] $LogName) {
    $Log = Join-Path $Logs "$LogName.log"
    $Process = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" `
        -ArgumentList "$Operation `"$Msi`" /qn /norestart /l*v `"$Log`"" -Wait -PassThru
    if ($Process.ExitCode -ne 0) {
        Get-Content -LiteralPath $Log -Tail 60 -ErrorAction SilentlyContinue | Write-Host
        throw "Windows Installer $LogName failed with exit code $($Process.ExitCode)."
    }
}

function Get-Inventory([string] $Root) {
    Get-ChildItem -LiteralPath $Root -File -Recurse -Force | ForEach-Object {
        $_.FullName.Substring($Root.Length + 1)
    }
}

Invoke-Installer '/i' 'install'
try {
    $Expected = @(Get-Inventory $Payload)
    $Actual = @(Get-Inventory $Install)
    if (Compare-Object -ReferenceObject ($Expected + $Marker) -DifferenceObject $Actual -CaseSensitive) {
        throw 'Installed file inventory differs from the portable payload plus the MSI marker.'
    }
    foreach ($File in $Expected) {
        $Before = (Get-FileHash -LiteralPath (Join-Path $Payload $File)).Hash
        $After = (Get-FileHash -LiteralPath (Join-Path $Install $File)).Hash
        if ($Before -ne $After) { throw "MSI changed the contents of $File" }
    }
    if (!(Test-Path -LiteralPath $Shortcut -PathType Leaf)) { throw 'Start menu shortcut is missing.' }

    # A missing key file should be restored by repair.
    $MarkerPath = Join-Path $Install $Marker
    $MarkerHash = (Get-FileHash -LiteralPath $MarkerPath).Hash
    Remove-Item -LiteralPath $MarkerPath
    Invoke-Installer '/fomus' 'repair'
    if ((Get-FileHash -LiteralPath $MarkerPath).Hash -ne $MarkerHash) { throw 'Repair did not restore the marker.' }
} finally {
    Invoke-Installer '/x' 'uninstall'
}
if ((Test-Path -LiteralPath $Install) -or (Test-Path -LiteralPath $Shortcut)) {
    throw 'MSI uninstall left the installation directory or Start menu shortcut behind.'
}
Write-Host 'MSI install, payload integrity, repair, and uninstall passed.'
