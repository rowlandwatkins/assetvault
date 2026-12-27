# Desktop installer prototypes

The Windows installers are for CI validation, not release downloads. The full portable ZIP, signed core/full updater routes, and [Linux packages](packaging.md) are unchanged.

## Windows: WiX MSI

The Windows CI installer job verifies the full portable ZIP checksum and builds an x64 per-machine MSI with WiX 5.0.2. The MSI installs to `Program Files\AssetVault`, adds a Start menu shortcut, and carries the whole ZIP payload, including models, DLLs and notices. Its only additional installed file is `assetvault-msi.txt`. The app recognizes that marker and directs users to a newer Setup.exe or MSI; a portable copy in a different folder keeps its in-app updater.

Use **`AssetVault-windows-x86_64-setup.exe`** for a normal install. Keep the product-specific filename; WiX rejects the bare `Setup.exe` name. The bundle embeds Microsoft's signed [x64 Visual C++ Redistributable](windows-vc-redist-lock.json) and runs it before the MSI when the installed runtime is missing or older than the bundled version. Interactive Setup explains this and requires acceptance of the linked Microsoft runtime licence before enabling Install. The licence link needs a browser connection, but the payload itself is offline. Uninstall leaves the shared runtime in place. The standalone MSI and ZIP do not install the redistributable; deploy it separately for those formats.

The standard WiX Setup window uses the [AssetVault logo](../assets/icon-256.png). The executable and standalone MSI's Installed apps entry use [`packaging/assetvault.ico`](../packaging/assetvault.ico), a multi-size icon derived from the same PNG. Regenerate the icon if the artwork changes:

```sh
python -c "from PIL import Image; Image.open('assets/icon-256.png').save('packaging/assetvault.ico', sizes=[(n,n) for n in (16,24,32,48,64,128,256)])"
```

The MSI has a stable `UpgradeCode`, path-based component IDs, and a major-upgrade rule that rejects downgrades. It contains no custom actions that modify vaults, settings or photo folders. CI checks installed files against the ZIP byte-for-byte, repairs a deleted marker, removes the app and shortcut, and verifies that the installed ONNX Runtime DLL loads when installed via Setup.

Public workflow runs build and test the MSI and Setup.exe but do not upload either installer. The installer artifacts are enabled only in private repositories. The existing portable CI ZIP remains an artifact; no installer is published via GitHub Releases or routed through `latest.json`.

For a standalone MSI rehearsal, use a clean disposable x64 Windows VM and run as administrator with Python 3.13, WiX 5.0.2, and its .NET runtime available. Extract the full Windows ZIP to `payload`, then run from the matching checkout:

```powershell
python scripts/package-windows-msi.py payload wix-build/AssetVault.wxs
wix build -arch x64 -out AssetVault-windows-x86_64.msi wix-build/AssetVault.wxs
./scripts/test-windows-msi.ps1 -Msi AssetVault-windows-x86_64.msi -Payload payload -LogDirectory msi-logs
```

For a clean Setup rehearsal, run `scripts/test-windows-setup.ps1 -Setup <setup.exe> -LogDirectory msi-logs -RequireMissingRuntime`. Native Windows 11 KVM rehearsals using the published v0.6.0 ZIP verified install, file integrity, repair and uninstall, the logo and acceptance checkbox, and offline runtime installation and reuse. A separate clean KVM overlay rebuilt the bundle from the exact portable ZIP of [hosted run 52081894485](https://github.com/rowlandwatkins/assetvault/actions/runs/52081894485). It passed interactive install, Start menu launch, a synthetic photo check and uninstall/reinstall. The run verified that ONNX Runtime loads, not model inference.

Before release, verify a major upgrade and downgrade rejection, a locked app/DLL upgrade, rollback, standard-user launch, and side-by-side portable use with synthetic vaults and settings. Confirm the [Windows distribution terms](licensing.md#windows-binary-and-installer), sign and timestamp both installers, and test a browser download on a clean VM.
