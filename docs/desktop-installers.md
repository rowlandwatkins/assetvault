# Desktop installer proposals

These formats are not published yet. A local macOS DMG prototype is available; the Windows MSI is still a proposal. The existing full portable archives, signed core/full updater routes, and [Linux packages](packaging.md) are unchanged.

| Platform | Proposed download | Who installs later updates? |
| --- | --- | --- |
| Windows x64 | WiX Toolset MSI, initially per-machine under `Program Files` | A newer MSI. The portable ZIP continues to use the in-app updater. |
| macOS Apple silicon | Read-only DMG containing `AssetVault.app` and an `Applications` shortcut | The existing updater can continue after the user copies the app to an eligible writable location. The DMG is not an updater archive. |

## Windows: WiX MSI

- Build from the same verified full Windows payload as the portable ZIP. Include the same models, runtime DLLs, license, notices, optional source information, and checksums. Pin the WiX toolset and extensions; check the installed file inventory against the ZIP with any MSI-only marker documented separately.
- Use a stable `UpgradeCode`, stable component identities for unchanged resources, and major-upgrade rules that reject downgrades. Prototype a Start menu shortcut and clean uninstall before adding file associations or other optional shell integration.
- Explicitly recognize the MSI-owned installation and direct users to a newer MSI. Do not depend solely on access to `Program Files` to stop the portable updater, and never let it replace MSI-owned files. A portable ZIP in a different location remains independent. Installation, upgrade, repair, and uninstall must leave vaults, user settings, and photo folders alone.
- Rehearse clean install, upgrade, uninstall, repair, a running app or locked DLL, a failed install, and side-by-side portable use in disposable Windows VMs. Verify standard-user launch after installation by an admin. Assess Authenticode signing and timestamping before publication; an unsigned MSI is not a SmartScreen solution.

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
