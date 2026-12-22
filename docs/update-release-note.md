### SigLIP model-pin transition — full package required once

The next candidate replaces `vision_model_fp16.onnx` with a reproducible export from Google's canonical checkpoint. Its SHA-256 changes, so **AssetVault 0.5.3 and earlier installations must install the full package once** before later core updates. Core updates preserve tag models only when their hashes exactly match the new manifest. The WD model pin is unchanged. Back up separately, download the **full** archive (not `-core-`), verify its checksum, and install it in a new location as described below.

### AssetVault 0.5.3

- Import photos into encrypted vaults in the background. **Activity → Local tasks** shows progress, duplicates, skipped files and cancellation; already committed photos stay in the vault, and individual originals over 512 MiB are skipped.
- Prevent competing vault writers in cooperating instances, clear stale People filters on vault reselection, and keep decrypted filenames out of vault task labels. No vault format migration is required.
- Save vault face scans and multi-photo edits before changing the visible People index. Retry unsaved scans without repeating successful work.
- Keep only the latest pending video frame when playback outpaces the interface; recordings seek/replay more reliably.
- Check downloaded media in the selected destination, refuse overwriting existing media and metadata sidecars, report sidecar conflicts separately, and number same-day tag CSV reports instead of overwriting earlier copies. Archive updates check staging and destination folders before adding files; interrupted updates may need a refresh and retry.
- Include `LICENSE` and offline `THIRD_PARTY_NOTICES.txt` in full and core packages, verify pinned Windows runtime downloads, and update ZIP and signed-manifest verifier dependencies while retaining the existing release signing key.
- Updates now stage a complete replacement beside the installation, retain the previous version for recovery, expose **Show previous installation** in Settings, and check the new version on its first frame. Portable Linux/Windows self-updates require a dedicated app folder. On macOS and Linux, eligible older managed backups may move to the system Trash after later tracked launches; Windows backup cleanup stays manual.
- Refreshed the in-app User Guide and 26 guide screenshots for the current interface, tags/tag viewer/user viewer, Local tasks, updates recovery and licensing notices.

### Upgrading from AssetVault 0.5.0–0.5.2? Install the full package once

Those versions use an older installer that cannot safely replace your installation. **Do not use Restart & Install in the old app.** It may show an available update followed by “No update archive is published for this platform.” This is expected.

1. Quit AssetVault, wait for any update helper to finish and back up your vaults separately.
2. Download the **full** archive for your system from this release (not the smaller file with `-core-` in its name). Check its SHA-256 against the matching checksum file.
3. **Windows or portable Linux:** extract into a new, empty folder. Do not merge installations or copy old DLLs. **macOS:** put the new app in a separate folder without replacing the old app. For distribution-managed Linux installations, use your package manager instead.
4. Open the new copy directly, check its version and location, then update your shortcuts. Keep the old copy until satisfied. Do not open the same vault in both versions at once.

This one-time installation does not create an automatic backup. Future compatible releases can use the new in-app updater.
