# Sign an AssetVault MSI, or a Burn bundle already built around that signed MSI.
# Run on a Windows signing host. No private-key export or password is needed.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Msi', 'Bundle')][string] $Kind,
    [Parameter(Mandatory)][string] $InputFile,
    [Parameter(Mandatory)][string] $OutputFile,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string] $CertificateThumbprint,
    [Parameter(Mandatory)][uri] $TimestampUrl,
    [string] $SignTool = 'signtool.exe',
    [string] $Wix = 'wix.exe',
    [switch] $MachineStore
)

$ErrorActionPreference = 'Stop'
if (!$TimestampUrl.IsAbsoluteUri -or $TimestampUrl.Scheme -notin @('http', 'https')) {
    throw 'Supply an explicit HTTP(S) RFC 3161 timestamp server.'
}
$Source = (Resolve-Path -LiteralPath $InputFile).Path
$Destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputFile)
$Extension = if ($Kind -eq 'Msi') { '.msi' } else { '.exe' }
if ([IO.Path]::GetExtension($Source) -ne $Extension -or [IO.Path]::GetExtension($Destination) -ne $Extension) {
    throw "$Kind expects $Extension input and output files."
}
if ((Test-Path -LiteralPath $Destination) -or [IO.Path]::GetFileName($Destination) -ieq 'setup.exe') {
    throw 'Use a new, product-specific output filename; do not overwrite or use Setup.exe.'
}
if ((Get-AuthenticodeSignature -LiteralPath $Source).Status -ne 'NotSigned') {
    throw 'Expected an unsigned input. This procedure never replaces an existing signature.'
}
$OutputDirectory = [IO.Path]::GetDirectoryName($Destination)
$Work = (New-Item -ItemType Directory -Path (Join-Path $OutputDirectory ('.av-sign-' + [guid]::NewGuid()))).FullName
$Staged = Join-Path $Work ([IO.Path]::GetFileName($Destination))

function Invoke-NativeTool([string] $Tool, [string[]] $ToolArgs) {
    & $Tool @ToolArgs
    if ($LASTEXITCODE -ne 0) { throw "$Tool $($ToolArgs[0]) failed (exit $LASTEXITCODE)." }
}

function Assert-Signature([string] $File) {
    Invoke-NativeTool $SignTool @('verify', '/pa', '/tw', '/v', $File)
    $Signature = Get-AuthenticodeSignature -LiteralPath $File
    if ($Signature.Status -ne 'Valid' -or
        $Signature.SignerCertificate.Thumbprint -ne $CertificateThumbprint -or
        !$Signature.TimeStamperCertificate) {
        throw "Expected a trusted, RFC 3161 timestamped signature from the selected certificate: $File"
    }
}

function Add-Signature([string] $File) {
    $SignArgs = @('sign', '/fd', 'SHA256', '/sha1', $CertificateThumbprint,
                  '/tr', $TimestampUrl.AbsoluteUri, '/td', 'SHA256')
    if ($MachineStore) { $SignArgs += '/sm' }
    Invoke-NativeTool $SignTool ($SignArgs + $File)
    Assert-Signature $File
}

try {
    if ($Kind -eq 'Msi') {
        Copy-Item -LiteralPath $Source -Destination $Staged
        # Downloaded or offline input can be read-only; only the copy is signed.
        (Get-Item -LiteralPath $Staged).IsReadOnly = $false
        Add-Signature $Staged
    } else {
        $Payloads = Join-Path $Work 'payloads'
        # WiX 5 reads the payload name mapping when it extracts the BA manifest.
        Invoke-NativeTool $Wix @('burn', 'extract', $Source, '-out', $Payloads,
                                '-outba', (Join-Path $Work 'bootstrapper'))
        $EmbeddedMsi = @(Get-ChildItem -LiteralPath $Payloads -File -Filter '*.msi' -Recurse)
        if ($EmbeddedMsi.Count -ne 1) { throw 'Expected exactly one embedded AssetVault MSI.' }
        Assert-Signature $EmbeddedMsi[0].FullName

        $Engine = Join-Path $Work 'AssetVault-BurnEngine.exe'
        Invoke-NativeTool $Wix @('burn', 'detach', $Source, '-engine', $Engine)
        Add-Signature $Engine
        Invoke-NativeTool $Wix @('burn', 'reattach', $Source, '-engine', $Engine, '-o', $Staged)
        # WiX detach prepares a new unsigned image, not Burn's restored cached engine.
        # Verify the cached copy in the Windows install acceptance test.
        Add-Signature $Staged
    }
    # Move refuses to overwrite if another signing process produced the destination.
    [IO.File]::Move($Staged, $Destination)
    Get-FileHash -LiteralPath $Destination -Algorithm SHA256
} finally {
    Remove-Item -LiteralPath $Work -Recurse -Force
}
