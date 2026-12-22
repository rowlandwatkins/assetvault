# Run from a clean CI checkout. Verify required release archives before unpacking.
param([switch]$SkipMpv)
$ErrorActionPreference = 'Stop'
function Get-VerifiedArchive($Url, $Archive, $Sha256) {
    Invoke-WebRequest -Uri $Url -OutFile $Archive
    if ((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne $Sha256) {
        throw "SHA-256 mismatch for $Archive"
    }
}

if ((Test-Path ort-runtime) -or (-not $SkipMpv -and (Test-Path mpv-dev))) {
    throw 'Extract runtime archives only into fresh directories.'
}
if ($SkipMpv -and -not $env:LIBMPV_LIB_DIR) {
    throw 'Set LIBMPV_LIB_DIR to the pinned playback import-library directory when using -SkipMpv.'
}
if (-not $SkipMpv) {
    Get-VerifiedArchive 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z' 'mpv-dev.7z' '9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5'
}
Get-VerifiedArchive 'https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-win-x64-1.32.0.zip' 'ort-runtime.zip' 'aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127'

if (-not $SkipMpv) {
    & 'C:\Program Files\7-Zip\7z.exe' x -y '-ompv-dev' mpv-dev.7z | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Failed to extract mpv-dev.7z' }
    $dir = (Resolve-Path mpv-dev).Path
    "LIBMPV_LIB_DIR=$dir" | Out-File -FilePath $env:GITHUB_ENV -Encoding utf8 -Append
    $dir | Out-File -FilePath $env:GITHUB_PATH -Encoding utf8 -Append
}
Expand-Archive -LiteralPath ort-runtime.zip -DestinationPath ort-runtime
$runtime = (Resolve-Path 'ort-runtime\onnxruntime-win-x64-1.32.0\lib\onnxruntime.dll').Path
"ORT_DYLIB_PATH=$runtime" | Out-File -FilePath $env:GITHUB_ENV -Encoding utf8 -Append
