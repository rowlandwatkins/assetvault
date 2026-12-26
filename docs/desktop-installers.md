# Desktop installer proposals

These are proposals, not supported formats yet. Keep the existing full portable archives and signed core/full updater routes available while prototyping either format. Neither proposal changes the [Linux packages](packaging.md).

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

- Prototype this first: wrap the existing complete app bundle in a read-only `hdiutil` image with an `Applications` shortcut. Do not add a package installer, scripts, or a second payload. Verify that the copied app, including its notices, is unchanged from the one in the full ZIP.
- Keep publishing the existing ZIPs and leave `latest.json` pointing to them. The app should explain that it must be copied off the mounted image before updating. Rehearse launch and signed updates after copying to a writable destination, and clear error handling when the destination is not writable.
- A DMG alone does not improve Gatekeeper trust. With Developer ID available, sign the app and image, notarize and staple the distribution, and test the downloaded, quarantined image on a clean Mac. An ad-hoc-signed DMG remains a local prototype, not evidence of notarized distribution.
