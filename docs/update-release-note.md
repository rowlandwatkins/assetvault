### PrismVault 0.8.2

**On a Mac, download the `.dmg`.** On Windows, use the [Microsoft Store](https://apps.microsoft.com/detail/9NHZ8XMTLWTT) (an earlier version until its update is approved, and without the AI Browser) or the `windows-x86_64.zip`. Files with `core` in their name are only for the in-app updater.

- Refresh the open folder by itself when photos are added, changed, renamed or removed.
- Show the rest of your photos sooner at startup. Making the People portraits no longer holds up the thumbnails.
- Open **Insights** faster: results are saved, and only new or changed photos are read again. Results for a vault are stored encrypted.
- Choose a 12-hour or 24-hour clock in **Settings**. Insights now shows hours as "10 AM" instead of "10a".
- Fix some iPhone photos appearing upside down for a moment at startup.
- Fix the tallest bar in Insights charts being slightly too short and out of line.
- Say how a photo is turned in plain words in the EXIF tab, such as "Rotated 180°".
- Remove the coloured square behind the taskbar icon in the Microsoft Store version.

There is no 0.8.1 download: that version went only to the Microsoft Store.

### PrismVault 0.8.0

- Lock vaults without closing them: use the **Lock** button above a vault's photos, or **File → Lock All Vaults** (⌘L, Ctrl+L on Windows and Linux).
- Show HEIC and AVIF photos on Windows, in folders and vaults. Some PCs first need extensions from the Microsoft Store; the app says which.
- Stop clicks beside the vault password box reaching the photos behind it.
- Retake the User Guide pictures with the new name.
- Offer a signed and notarized disk image for Mac, so macOS no longer blocks the download.
- Say correctly that the Mac app needs macOS 15 or later. Earlier versions claimed macOS 13, but include video libraries built for 15.

### PrismVault 0.7.0 (Microsoft Store only, 2026-12-28)

- **AssetVault is now PrismVault.** Settings, vaults and in-app updates carry over. Download and program file names still say `assetvault`.
- Fix MCP mixing up files whose names contain invalid characters. Version 0.6.0 is affected.
- Show saved thumbnails while a folder is still being scanned.
- Limit how much memory and work a vault file can demand when it is unlocked.
- Stop a console window opening with the Windows app.
- Fix new vaults on Windows being saved without the `.pvlib` ending, which stopped **Open** from accepting them. Existing vaults without it now open too.
- Show the app name and icon in the Windows title bar.
- Fix **Open in Maps** on Windows losing part of the map link.
- Add a Microsoft Store version without the AI Browser or Danbooru tags. The other downloads keep both.

### AssetVault 0.6.0

- Add a headless **MCP 2025-11-25 stdio server** using `rust-mcp-sdk` 1.1.1 LTS. Eight tools cover allowlisted source listing, asset search, EXIF/asset metadata, People listing, favorites, keywords, and vault unlock/lock. Roots are explicit, IDs are opaque, hidden items and symlinks are excluded, mutations require `--allow-mutations`, and vault passwords use client elicitation rather than tool arguments. The server does not expose a live-GUI or HTTP bridge.
- Add an independent Python JSON-RPC client and synthetic encrypted-vault fixture. The client verifies typical operations, annotations, concurrent requests, wrong-password/cancellation handling, lock/reopen persistence, clean EOF, and password redaction. Service tests cover real folder/SQLite/sidecar/vault persistence and byte-identical original photos.
- Add the compact source-creation menu and selected-source progress ring. Only **New Source…** is enabled while other creation workflows remain unspecified; progress describes the selected folder or vault rather than an aggregate estimate.
- Add the library **Insights** dashboard with real folder/unlocked-vault aggregation, favorites and EXIF coverage, photo-only capture charts and anniversaries, Photography Style, Cameras Used, and truthful face-scan coverage. Chart hover is chart-local and locked vaults are never decrypted for aggregation.
- Add EXIF-backed **No Date**, **On This Day**, **2000s**, **2010s**, and **2020s** filters for the current folder or unlocked vault, distinguishing missing, unreadable, and not-yet-loaded metadata.
- Add confirmed-empty and defined **People** states, stable person filters, the **No People Yet** workspace empty state, and shortcut-safe modal/inline renaming.
- Validation includes **421 Linux tests with 5 ignored**, **411 macOS tests with 4 ignored**, and **185 independent MCP client assertions on each platform**, including explicit 0.6.0 version checks. Strict Linux/macOS Clippy, Windows GNU compilation, all 7 guide-provenance tests, and packaging/manifest checks passed. RustSec reported no vulnerabilities and the same six known unmaintained warnings. The notice inventory is complete at **854 package versions / 516 unique texts / zero unresolved**. The macOS 0.6.0 bundle passed strict deep codesign; executable SHA-256: `9152aab16d659142c8386e46657e7829ec208cef1599b5b19a96f2fcfe8d1f4f`. Release workflow **51781496268** completed successfully across macOS, Windows, Linux, Arch Linux, Windows playback sources, and publishing. Release **497301849** was published at **2026-12-25T12:28:48Z** with **22 assets**. Independent streamed verification passed every asset size/SHA-256 and all 10 checksum sidecars; the exact 1,254-byte `latest.json` matched all six core/full archives and three v2 routes, and its Ed25519 signature verified. Manifest SHA-256: `1765403bb4e89920c127232a24f5b8dfb34eabb03e820dee3295396c7eaa866f`. Native Windows GUI, real-window macOS controls/pickers/Fullscreen/Reveal, true OS-level Reduce Motion, and third-party MCP client acceptance remain manual follow-ups. Documented distribution/legal evidence limitations remain; this release is not legal clearance.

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
