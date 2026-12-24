### AssetVault 0.5.5

- Reorganize Image Browser navigation into collapsible **Library** and **Sources** sections with **All Items**, **Favorites**, and **Hidden** filters, folder/vault rows, keyboard navigation, and a dedicated no-sources empty state. Section and source-list additions/removals use reversible height/opacity transitions with right-aligned hover-only disclosure arrows and Reduced Motion handling.
- Add numbered Activity-rail shortcuts: **⌘1** Images, **⌘2** AI Browser, **⌘3** People, **⌘4** Settings, **⌘5** Guide, and **⌘6** appearance on macOS. Pressing **⌘1** again in Images toggles Sources; Gallery number-key zoom remains unchanged.
- Add image-card-only context menus and a live fuzzy **Command…** palette (**⌘C** in the macOS Browser context, **Ctrl+Shift+P** elsewhere), plus non-destructive folder management. Text Copy/Paste shortcuts are preserved.
- Add persistent **Hide/Unhide** controls and **Settings → Show hidden images**. Folder hides store canonical paths; vault hides use encrypted concepts without plaintext filenames or markers. Hiding never deletes the original. Move SDR badges to the card top-left while preserving AI/HDR badge placement.
- Edit captions and comma-separated keywords in the Tags tab. Folder text uses atomic, explicit **version 1** `*.assetvault-meta.json` sidecars with legacy decoding and unsupported-version rejection; vault captions/keywords are saved through encrypted, grouped commits.
- Add a manual missing-person workflow with a draggable/resizable face box, a People properties tab with real folder/vault face thumbnails and assignment state, and persistent folder/vault favorites and inspector actions.
- Refresh the Activity rail with optional labels and scalable icons, independent **Tasks**/**Downloads** tabs, structured stage progress and guarded ETAs. Add animated properties sections, icon tabs, wrapping metadata, responsive panels/grids, adaptive compact labels, and macOS video title-bar clearance.
- Fix the optional Liquid Glass root surface so an opaque app background no longer hides the native glass host. This remains an opt-in macOS 26+ prototype; offscreen captures do not establish real-window refraction acceptance.
- Apply compatible Rust dependency updates and refresh all **26** User Guide images with synthetic/loopback fixtures and complete capture provenance.
- Validation includes **390 Linux tests with 4 ignored**, **380 macOS tests with 3 ignored**, strict Linux/macOS Clippy, Windows GNU compilation, all **38 relevant offline checks**, RustSec with no vulnerabilities and six known maintenance warnings, and a macOS 0.5.5 bundle that passed strict deep codesign. Native Windows GUI, real-window macOS controls/pickers/Fullscreen/Reveal, and true OS-level Reduce Motion remain manual acceptance items. Documented distribution/legal evidence limitations remain; this release is not legal clearance.

### SigLIP model-pin transition — full package required once

AssetVault 0.5.4 replaces `vision_model_fp16.onnx` with a reproducible export from Google's canonical checkpoint. Its SHA-256 changes, so **AssetVault 0.5.3 and earlier installations must install the full package once** before later core updates. Core updates preserve tag models only when their hashes exactly match the new manifest. The WD model pin is unchanged. Back up separately, download the **full** archive (not `-core-`), verify its checksum, and install it in a new location as described below.

### AssetVault 0.5.4

- Reproduce SigLIP 2 vision and builder-only text ONNX towers directly from Google's pinned canonical checkpoint, with hash-locked export tools, numerical validation, and byte-identical model outputs on repeated Linux exports. The reviewed 140-label vocabulary and `labels.bin` are retained.
- Use reproducible, hash-pinned playback and source packages: self-contained macOS and Windows bundles, exact macOS playback UUID/source verification, and system `libmpv` on Linux. **AppImage is discontinued**; supported Linux formats are the portable tarball, `.deb`, and pacman package. AUR remains unsupported.
- Keep the updater's complete-folder staging, recovery, retained previous installation, and v2-only routes. The SigLIP vision-pin transition above requires one full installation for v0.5.3 and earlier before later core updates.
- Add HEIF HDR/SDR badges, retain STL/OBJ/3MF support, and complete focused warning/dead-code cleanup without changing the supported 3D formats.
- Refresh guide/media provenance, the original 140-label semantic vocabulary, Natural Earth regeneration, deterministic source archives, and offline third-party notices. AssetVault's own code remains MIT; third-party terms are unchanged.
- Describe the application explicitly as cross-platform for macOS, Windows, and Linux. Validation includes clean offline Linux and macOS builds, real face/SigLIP/Danbooru inference, deterministic recipient source archives, strict macOS codesign, all 51 locked playback UUIDs, and native Windows CI. Release artifacts and the signed update manifest are verified before publication.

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
