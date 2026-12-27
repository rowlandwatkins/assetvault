# Run only on a disposable Windows x64 runner, as an administrator.
param(
    [Parameter(Mandatory)][string] $Setup,
    [Parameter(Mandatory)][string] $LogDirectory,
    [switch] $RequireMissingRuntime,
    [switch] $VerifyCachedSignature
)

$ErrorActionPreference = 'Stop'
$Setup = (Resolve-Path -LiteralPath $Setup).Path
$Logs = (New-Item -ItemType Directory -Force -Path $LogDirectory).FullName
$Install = Join-Path $env:ProgramFiles 'AssetVault'
$Lock = Get-Content -LiteralPath "$PSScriptRoot/../docs/windows-vc-redist-lock.json" -Raw | ConvertFrom-Json
$VCRuntimeKey = 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64'
if (Test-Path -LiteralPath $Install) { throw 'Setup rehearsal needs a clean AssetVault install path.' }
if ($VerifyCachedSignature) {
    $SetupSignature = Get-AuthenticodeSignature -LiteralPath $Setup
    if ($SetupSignature.Status -ne 'Valid' -or !$SetupSignature.TimeStamperCertificate) {
        throw 'The signed Setup rehearsal needs a valid, timestamped outer signature.'
    }
}

function Assert-CachedEngineSignature([string] $InstallLog) {
    # Burn logs the exact cache path for this installed bundle, not for a related product.
    $CacheLine = @(Select-String -LiteralPath $InstallLog -Pattern "Caching bundle from: '.+' to: '(.+)'$" |
        Select-Object -Last 1)
    if ($CacheLine.Count -ne 1) { throw 'Could not identify the installed Burn engine in the Setup log.' }
    $CachedEngine = $CacheLine[0].Matches[0].Groups[1].Value
    if ((Get-Item -LiteralPath $CachedEngine).Length -ge (Get-Item -LiteralPath $Setup).Length) {
        throw 'Expected the cached Burn engine without the attached payloads.'
    }
    $Signature = Get-AuthenticodeSignature -LiteralPath $CachedEngine
    if ($Signature.Status -ne 'Valid' -or !$Signature.TimeStamperCertificate -or
        $Signature.SignerCertificate.Thumbprint -ne $SetupSignature.SignerCertificate.Thumbprint) {
        throw 'Expected a valid, timestamped cached Burn engine from the Setup publisher.'
    }
    Write-Host 'Verified the signature on the installed cached Burn engine.'
}

# Burn prefers a payload beside Setup, which would hide a broken download.
if (Test-Path -LiteralPath (Join-Path (Split-Path $Setup) 'VC_redist.x64.exe')) {
    throw 'Remove VC_redist.x64.exe from beside Setup before testing its download.'
}

function Test-RuntimeReady {
    $Entry = Get-ItemProperty -LiteralPath $VCRuntimeKey -ErrorAction SilentlyContinue
    return $Entry.Installed -eq 1 -and [version]($Entry.Version -replace '^v', '') -ge [version]$Lock.version
}

function Invoke-Setup([string] $Operation, [string] $Log) {
    $Process = Start-Process -FilePath $Setup -ArgumentList "$Operation -quiet -norestart -log `"$Log`"" -Wait -PassThru
    if ($Process.ExitCode -ne 0) {
        Get-Content -LiteralPath $Log -Tail 40 -ErrorAction SilentlyContinue | Write-Host
        throw "AssetVault Setup $Operation failed with exit code $($Process.ExitCode)."
    }
}

# Loading the actual DLL resolves its native dependencies. Deleting the app
# shortly afterwards also requires us to release the test's DLL handle.
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class AssetVaultOrtSmoke {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
    [DllImport("kernel32.dll", CharSet = CharSet.Ansi, ExactSpelling = true)]
    private static extern IntPtr GetProcAddress(IntPtr module, string name);
    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool FreeLibrary(IntPtr module);

    public static void Check(string path) {
        // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32
        IntPtr handle = LoadLibraryEx(path, IntPtr.Zero, 0x900);
        if (handle == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        try {
            if (GetProcAddress(handle, "OrtGetApiBase") == IntPtr.Zero)
                throw new InvalidOperationException("ONNX Runtime API export not found.");
        } finally {
            FreeLibrary(handle);
        }
    }
}
'@

if ($RequireMissingRuntime -and (Test-RuntimeReady)) {
    throw 'This rehearsal requires the pinned x64 runtime version not to be installed yet.'
}

# A layout downloads the runtime even when this machine already has it installed.
$Layout = Join-Path ([IO.Path]::GetTempPath()) ('av-layout-' + [guid]::NewGuid())
try {
    $LayoutLog = Join-Path $Logs 'setup-layout.log'
    Invoke-Setup "-layout `"$Layout`"" $LayoutLog
    if ((Get-FileHash -LiteralPath (Join-Path $Layout 'VC_redist.x64.exe') -Algorithm SHA256).Hash -ne $Lock.sha256) {
        throw 'Setup downloaded a different Visual C++ redistributable.'
    }
    if (!(Select-String -LiteralPath $LayoutLog -SimpleMatch $Lock.url)) {
        throw 'Setup did not download the runtime from the pinned Microsoft URL.'
    }
    Write-Host 'Setup downloaded the pinned Visual C++ runtime from Microsoft.'
} finally {
    Remove-Item -LiteralPath $Layout -Recurse -Force -ErrorAction SilentlyContinue
}
$Attempts = if ($RequireMissingRuntime) { 2 } else { 1 }
for ($Attempt = 1; $Attempt -le $Attempts; $Attempt++) {
    $HadRuntime = Test-RuntimeReady
    $InstallLog = Join-Path $Logs "setup-install-$Attempt.log"
    Invoke-Setup '-install' $InstallLog
    try {
        if (!(Test-RuntimeReady)) { throw 'Setup did not install a compatible x64 runtime.' }
        $RanRedist = [bool](Select-String -LiteralPath $InstallLog -SimpleMatch 'Applying execute package: VcRuntimeX64')
        if ($RanRedist -eq $HadRuntime) { throw 'Setup did not honor Visual C++ runtime detection.' }
        if (!(Test-Path -LiteralPath (Join-Path $Install 'assetvault-msi.txt') -PathType Leaf)) {
            throw 'Setup did not install the MSI payload.'
        }
        [AssetVaultOrtSmoke]::Check((Join-Path $Install 'onnxruntime.dll'))
        if ($VerifyCachedSignature) { Assert-CachedEngineSignature $InstallLog }
        Write-Host "Setup pass ${Attempt}: redist executed=$RanRedist; installed ONNX Runtime loaded."
    } finally {
        Invoke-Setup '-uninstall' (Join-Path $Logs "setup-uninstall-$Attempt.log")
    }
    if (Test-Path -LiteralPath $Install) { throw 'Setup uninstall left the application install behind.' }
    if (!(Test-RuntimeReady)) { throw 'Setup uninstall removed the shared redistributable.' }
}
