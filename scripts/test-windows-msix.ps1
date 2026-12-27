
# Run only on a clean disposable Windows x64 runner, as an administrator.
# Signs a copy with a throwaway certificate, installs it, checks the Store
# edition, and removes the package and certificate again.
param(
    [Parameter(Mandatory)][string] $Msix,
    [Parameter(Mandatory)][string] $Payload,
    [Parameter(Mandatory)][string] $SignTool
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Payload = (Resolve-Path -LiteralPath $Payload).Path
$Work = (New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) "assetvault-msix-$PID")).FullName
$Copy = Join-Path $Work 'AssetVault.msix'
Copy-Item -LiteralPath $Msix -Destination $Copy

Add-Type -AssemblyName System.IO.Compression.FileSystem
$Zip = [IO.Compression.ZipFile]::OpenRead($Copy)
try {
    $Reader = [IO.StreamReader]::new($Zip.GetEntry('AppxManifest.xml').Open())
    try { $Manifest = [xml]$Reader.ReadToEnd() } finally { $Reader.Dispose() }
} finally { $Zip.Dispose() }
$Name = $Manifest.Package.Identity.Name
$Runtime = $Manifest.Package.Dependencies.PackageDependency
if (Get-AppxPackage -Name $Name) { throw "$Name is already installed; use a clean runner." }

function Get-Edition([string] $Exe) {
    # A GUI-subsystem program needs redirected output, not a console.
    $Info = [Diagnostics.ProcessStartInfo]::new($Exe, '--edition')
    $Info.UseShellExecute = $false
    $Info.RedirectStandardOutput = $true
    $Process = [Diagnostics.Process]::Start($Info)
    $Output = $Process.StandardOutput.ReadToEndAsync()
    if (!$Process.WaitForExit(30000)) { $Process.Kill(); throw "$Exe --edition did not exit." }
    $Output.Result.Trim()
}

$Certificate = $null
$Trusted = $null
try {
    $Certificate = New-SelfSignedCertificate -Type Custom -KeyUsage DigitalSignature `
        -Subject $Manifest.Package.Identity.Publisher -CertStoreLocation Cert:\CurrentUser\My `
        -NotAfter (Get-Date).AddDays(1) `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    $Public = Join-Path $Work 'publisher.cer'
    Export-Certificate -Cert $Certificate -FilePath $Public | Out-Null
    $Trusted = Import-Certificate -FilePath $Public -CertStoreLocation Cert:\LocalMachine\TrustedPeople
    & $SignTool sign /fd SHA256 /sha1 $Certificate.Thumbprint $Copy
    if ($LASTEXITCODE -ne 0) { throw 'Test signing failed.' }

    Get-AppxPackage -Name $Runtime.Name | ForEach-Object { Write-Host "Runtime present: $($_.PackageFullName)" }
    Write-Host "Runtime required: $($Runtime.Name) $($Runtime.MinVersion)"
    Add-AppxPackage -Path $Copy
    $Package = Get-AppxPackage -Name $Name
    if ($Package.Status -ne 'Ok') { throw "Package status is $($Package.Status)." }

    # Left out of the Store package; see OMITTED in package-windows-msix.py.
    $Omitted = 'tags\wd-vit-tagger-v3.onnx', 'tags\danbooru_tags.csv', 'tags\licenses\wd-vit-tagger-v3-LICENSE.txt'
    foreach ($File in Get-ChildItem -LiteralPath $Payload -File -Recurse -Force) {
        $Relative = $File.FullName.Substring($Payload.Length + 1)
        $Installed = Join-Path $Package.InstallLocation $Relative
        if ($Relative -in $Omitted) {
            if (Test-Path -LiteralPath $Installed) { throw "The Store package must not contain $Relative" }
            continue
        }
        if ((Get-FileHash -LiteralPath $File.FullName).Hash -ne (Get-FileHash -LiteralPath $Installed).Hash) {
            throw "MSIX changed the contents of $Relative"
        }
    }

    # The same executable must hide the online catalogue only when packaged.
    $Alias = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\prismvault.exe'
    $Edition = Get-Edition $Alias
    if ($Edition -ne 'store') { throw "Packaged copy reports the '$Edition' edition." }
    $Edition = Get-Edition (Join-Path $Payload 'assetvault.exe')
    if ($Edition -ne 'standard') { throw "Portable copy reports the '$Edition' edition." }

    # A live process is not enough: wait until the app shows a window.
    Start-Process "shell:AppsFolder\$($Package.PackageFamilyName)!PrismVault"
    $Window = $false
    for ($Attempt = 0; $Attempt -lt 60 -and !$Window; $Attempt++) {
        Start-Sleep -Seconds 1
        $Running = @(Get-Process assetvault -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -like "$($Package.InstallLocation)\*" })
        $Window = [bool]($Running | Where-Object { $_.MainWindowHandle -ne 0 })
    }
    $Running | Stop-Process -Force
    if (!$Window) { throw 'The packaged app did not show a window.' }
    Write-Host 'MSIX installed, opened as the Store edition and left the portable copy unrestricted.'
} finally {
    Get-AppxPackage -Name $Name | Remove-AppxPackage
    if ($Trusted) { Remove-Item -LiteralPath "Cert:\LocalMachine\TrustedPeople\$($Trusted.Thumbprint)" }
    if ($Certificate) { Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($Certificate.Thumbprint)" -DeleteKey }
    Remove-Item -LiteralPath $Work -Recurse -Force
}
if (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\prismvault.exe')) {
    throw 'MSIX uninstall left the command alias behind.'
}
