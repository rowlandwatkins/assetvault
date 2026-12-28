# Windows installer release checklist

**Status: hold publication of Setup.exe and the MSI.** This does not affect the [Microsoft Store version](microsoft-store.md), which is published, or the portable ZIP. The Windows CI lane can build and test both unsigned installers. Public CI does not upload them, and the tagged release workflow and portable updater do not publish or route to them. Do not remove that gate just because installation or test signing succeeds.

## Distribution decisions

| Item | Evidence | Before publishing |
| --- | --- | --- |
| Microsoft Visual C++ x64 Redistributable | Not included in Setup, which downloads the [pinned Microsoft file](windows-vc-redist-lock.json) and checks its hash. CI also verifies the file's Authenticode signature. | Confirm the pinned Microsoft URL still works and that no `VC_redist.x64.exe` or `/layout` folder is published with the installers. Embedding it instead would need a [Visual Studio licence that grants redistribution](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist). |
| WiX Burn and bootstrapper | WiX CLI and Bal/Util extensions are pinned at 5.0.2. Upstream [source snapshot](https://github.com/wixtoolset/wix/tree/aa65968c419420d32e3e1b647aea0082f5ca5b78) and [MS-RL terms](https://github.com/wixtoolset/wix/blob/aa65968c419420d32e3e1b647aea0082f5ca5b78/LICENSE.TXT). | All three NuGet packages identify this commit in their manifests. The local GitHub source archive contains `LICENSE.TXT`, Burn and bootstrapper sources (observed SHA-256 `9902f552b00a100a07f33c82eb3052d870a2e5cafce1548c543b8ea467eab474`). Prepare and include the required source and notices with the release; a local archive or link here is not recipient delivery. |
| Application payload | [PrismVault and third-party licence inventory](licensing.md#windows-binary-and-installer), including LGPL playback/bindings, MPL files and model/dataset evidence. | Reconcile the actual signed payload with the inventory. Satisfy source and replacement/relink obligations and resolve the model redistribution holds separately. |
| Publisher | The Ed25519 updater-manifest key does **not** sign Windows executables or install packages. | Identify the authorised Authenticode publisher and signing backend. A local or self-signed certificate is not release approval and does not establish public trust or SmartScreen reputation. |

## Authenticode order

Use an authorised Windows signing host with the Microsoft SDK's `signtool.exe`, the pinned WiX CLI, and a signing certificate available in its Windows `My` certificate store. The [signing helper](../scripts/sign-windows-installer.ps1) selects the certificate by thumbprint and supports the machine store with `-MachineStore`. It does not import, export, or accept private keys or passwords. A cloud signing service that requires its own SignTool provider may require a separate integration.

1. Build the unsigned, embedded-CAB MSI and sign it **before** building the Burn bundle. Use those same signed MSI bytes for the standalone MSI and for Burn's `MsiPath`. Burn hashes its payloads, so signing the standalone MSI afterward does not sign the embedded copy.
2. Build the unsigned bundle with the pinned Bal and Util extensions and the signed MSI. WiX leaves `VC_redist.x64.exe` beside the output; delete it and do not publish it. Keep the product-specific `AssetVault-windows-x86_64-setup.exe` filename; do not rename it to bare `Setup.exe`.
3. Sign the bundle. The helper verifies the embedded MSI, detaches and signs Burn's engine, verifies it before reattaching, then signs and verifies the full EXE. Each signing operation uses SHA-256 and requires a verifiable RFC 3161 timestamp. It writes a new output only after its checks pass.
4. Recompute and record checksums from the **final signed bytes**. Do not reuse unsigned checksums. Keep the signed portable updater manifest and routes separate from the installers.

From the repository root, with `unsigned/` and `signed/` directories already present and the tool paths and publisher inputs supplied by the signing operator:

```powershell
$auth = @{
    CertificateThumbprint = $env:ASSETVAULT_SIGNING_THUMBPRINT
    TimestampUrl = $env:ASSETVAULT_RFC3161_URL
    SignTool = $env:ASSETVAULT_SIGNTOOL
    Wix = $env:ASSETVAULT_WIX
}
./scripts/sign-windows-installer.ps1 -Kind Msi `
    -InputFile unsigned/AssetVault-windows-x86_64.msi `
    -OutputFile signed/AssetVault-windows-x86_64.msi @auth
# Now build unsigned/AssetVault-windows-x86_64-setup.exe around the signed MSI.
./scripts/sign-windows-installer.ps1 -Kind Bundle `
    -InputFile unsigned/AssetVault-windows-x86_64-setup.exe `
    -OutputFile signed/AssetVault-windows-x86_64-setup.exe @auth
```

## Clean Windows acceptance

After distribution approval, download the exact signed candidate with a real browser into a fresh Windows 11 VM. Leave SmartScreen, Defender and Windows security settings at their defaults. Verify the artifact hash, Authenticode publisher and RFC 3161 timestamp, and record the download's `Zone.Identifier` stream. Test interactive Setup, UAC publisher text and SmartScreen behaviour as observed; an Authenticode signature alone does not guarantee no warning. Repeat the installer lifecycle and separate standard-user launch with the exact signed candidate. Run `scripts/test-windows-setup.ps1` with `-VerifyCachedSignature` to check that the engine Windows actually caches is signed and timestamped by the Setup publisher. Do not use `wix burn detach` as a substitute: WiX detaches an image for signing, not Burn's restored cached engine. A local ISO copy or a test root imported into the guest is not this browser-download acceptance test.
