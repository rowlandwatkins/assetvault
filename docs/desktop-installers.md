# Desktop installer prototypes

These formats are not release downloads. The Windows installers are for CI validation, and the macOS DMG is a local prototype. The full portable archives, signed core/full updater routes, and [Linux packages](packaging.md) are unchanged.

| Platform | Installer | Who installs later updates? |
| --- | --- | --- |
| Windows x64 | WiX Setup.exe with the per-machine MSI, which downloads the Visual C++ runtime if needed; standalone MSI also available | A newer Setup.exe or MSI. The portable ZIP continues to use the in-app updater. |
| Windows x64 | [Microsoft Store MSIX](microsoft-store.md), without the AI Browser | Microsoft Store. |
| macOS Apple silicon | Read-only DMG containing `AssetVault.app` and an `Applications` shortcut | The existing updater can continue after the user copies the app to an eligible writable location. The DMG is not an updater archive. |

## Windows: WiX MSI

The Windows CI installer job verifies the full portable ZIP checksum and builds an x64 per-machine MSI with WiX 5.0.2. The MSI installs to `Program Files\AssetVault`, adds a Start menu shortcut, and carries the whole ZIP payload, including models, DLLs and notices. Its only additional installed file is `assetvault-msi.txt`. The app recognizes that marker and directs users to a newer Setup.exe or MSI; a portable copy in a different folder keeps its in-app updater.

Use **`AssetVault-windows-x86_64-setup.exe`** for a normal install. Keep the product-specific filename; WiX rejects the bare `Setup.exe` name. When the installed runtime is missing or older than the pinned version, Setup downloads the exact [x64 Visual C++ Redistributable](windows-vc-redist-lock.json) from Microsoft, checks its hash, and runs it before the MSI. The redistributable is not inside Setup, because [only licensed Visual Studio users may redistribute it](licensing.md#windows-binary-and-installer). Interactive Setup explains the download and requires acceptance of the linked Microsoft runtime licence before enabling Install.

Installing offline works if the PC already has the runtime. Otherwise install Microsoft's redistributable first, or run Setup with `/layout <folder>` on a connected PC and copy that folder across. Do not publish a layout folder: it contains Microsoft's file. Uninstall leaves the shared runtime in place. The standalone MSI and ZIP do not install the redistributable; deploy it separately for those formats.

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

For a clean Setup rehearsal, run `scripts/test-windows-setup.ps1 -Setup <setup.exe> -LogDirectory msi-logs -RequireMissingRuntime`. Native Windows 11 KVM rehearsals using the published v0.6.0 ZIP verified install, file integrity, repair and uninstall, the logo and acceptance checkbox, and runtime installation and reuse. Those runs used an earlier Setup that embedded the runtime. A separate clean KVM overlay rebuilt the bundle from the exact portable ZIP of [hosted run 52081894485](https://github.com/rowlandwatkins/assetvault/actions/runs/52081894485). It passed interactive install, Start menu launch, a synthetic photo check and uninstall/reinstall. The run verified that ONNX Runtime loads, not model inference.

In separate Windows 11 KVM rehearsals, quiet Setup upgraded while AssetVault was running and while a helper held `libmpv-2.dll` open. Windows Restart Manager closed the process holding the files in each case; both upgrades finished without a restart. A separate non-admin account launched the upgraded app through Start. Close AssetVault and save work before upgrading rather than relying on Restart Manager to close it. Interactive in-use prompts were not tested.

Follow the [Windows installer release checklist](windows-installer-release.md) for redistribution, Authenticode signing and clean-VM browser-download acceptance. Repeat upgrade, downgrade rejection, rollback, in-use upgrade, standard-user launch and side-by-side portable tests on the exact signed release candidate.

## macOS: drag-and-drop DMG

The local prototype wraps an existing signed, complete `AssetVault.app` in a read-only `hdiutil` image with an `Applications` shortcut. The image does not contain a package installer, scripts, or a second payload.

On macOS with Python 3, run these commands from the repo root. Use the complete app from the full release ZIP, or a complete [local build](../README.md#building) at `target/AssetVault.app`:

```sh
mkdir -p target/dmg-prototype
bash scripts/package-macos-dmg.sh target/AssetVault.app target/dmg-prototype/AssetVault-prototype.dmg
bash scripts/test-package-macos-dmg.sh target/AssetVault.app target/dmg-prototype/AssetVault-prototype.dmg
```

The test mounts the image read-only, checks its layout, copies the app to a scratch directory, and compares the copy with the source bundle. Strict codesign must pass both before packaging and after copying. Append `--launch` to the test command to eject the image and verify that LaunchServices can start the copy in headless help mode. This does not open a window or replace an existing app.

The Apple-silicon rehearsal wrapped the checksum-verified full v0.6.0 ZIP. The copied app matched all 81 bundle entries, including notices. LaunchServices started the copy in headless help mode after the image was ejected. Existing output and output inside the source bundle were rejected. macOS 27 printed `hdiutil` deprecation warnings; the script uses `hdiutil` for compatibility with older hosts.

The copied app is ad-hoc signed and `stapler validate` found no ticket on the DMG. Gatekeeper assessments were disabled on the test Mac and were not changed. This is not a Gatekeeper, Finder, or post-install update acceptance result.

Before release:

- For Finder acceptance, use a disposable macOS account with synthetic data. Mount the DMG, drag the app into an empty test folder, eject the image, then double-click the copy. Confirm the app opens from the copied path. Do not replace an existing installation. Record any Gatekeeper dialog separately; run that check with assessments enabled on a clean Mac using a quarantined download.
- Keep publishing the existing ZIPs and leave `latest.json` pointing to them. The app should explain that it must be copied off the mounted image before updating. Rehearse signed updates after copying to a writable destination, and clear error handling when the destination is not writable.
- A DMG alone does not improve Gatekeeper trust. With Developer ID available, sign the app and image, notarize and staple the distribution, and test the downloaded, quarantined image on a clean Mac. An ad-hoc-signed DMG remains a local prototype, not evidence of notarized distribution.
