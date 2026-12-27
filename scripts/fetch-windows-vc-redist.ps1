# Fetch and verify the Microsoft x64 redistributable that Setup.exe downloads.
# Building Setup needs its hash. Do not embed or publish this file.
param([Parameter(Mandatory)][string] $Output)

$ErrorActionPreference = 'Stop'
$Lock = Get-Content -LiteralPath "$PSScriptRoot/../docs/windows-vc-redist-lock.json" -Raw | ConvertFrom-Json
Invoke-WebRequest -UseBasicParsing -Uri $Lock.url -OutFile $Output
try {
    if ((Get-FileHash -LiteralPath $Output -Algorithm SHA256).Hash -ne $Lock.sha256) {
        throw 'Visual C++ redistributable checksum mismatch.'
    }
    $Signature = Get-AuthenticodeSignature -LiteralPath $Output
    if ($Signature.Status -ne 'Valid' -or
        $Signature.SignerCertificate.GetNameInfo('SimpleName', $false) -ne 'Microsoft Corporation') {
        throw "Visual C++ redistributable has no valid Microsoft Authenticode signature: $($Signature.Status)."
    }
} catch {
    Remove-Item -LiteralPath $Output
    throw
}
Write-Host "Verified Microsoft Visual C++ x64 Redistributable $($Lock.version)"
