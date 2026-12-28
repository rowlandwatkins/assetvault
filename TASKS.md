# AssetVault — Task List

> Design & architecture: see **[design.md](design.md)**.

## Status — 2026-12-28

Work has resumed. PrismVault 0.7.0 is live in the
[Microsoft Store](docs/microsoft-store.md). Version 0.8.0 is
the first GitHub release under the new name and the first with a
[signed Mac download](docs/macos-distribution.md). The
[parking notes](docs/parked-2026-12-27.md) keep the earlier validation evidence.

## In Progress

### Next-release acceptance

Use fresh portable installations or separate app bundles, isolated user settings, and synthetic folders/vaults. Record the exact artifact, OS, observed result and any blocker for each run. Passing the offline tests is a baseline, not native acceptance. Distribution obligations remain tracked separately below.

- [ ] **Signed upgrade and recovery (Linux, macOS, Windows)** — on separate copies of released v0.5.5, rehearse v0.6.0 with matching tag models (core) and with a missing tag model (full). Verify the archive selected, installed version after restart, and that the sample vault still opens. Reveal the previous installation and manually restore it without merging trees. Record recovery from an interrupted install on disposable copies. **Linux (Manjaro/Xvfb):** both signed upgrades, restart, MCP vault reads, and manual rollback verified. A stop after staging left v0.5.5 launchable. A separate interruption after directory exchange but before relaunch left both trees intact and v0.5.5 manually recoverable. File-manager reveal and crash/power-loss durability remain open. **Windows (KVM):** released v0.5.5 verified both downloads but silently failed to install. With the [helper launch fix](docs/windows-update-rehearsal.md), both verified payloads relaunched, opened the synthetic vault, and were manually restored. Retest with an app build that includes the fix; mid-move interruption and the macOS rehearsal remain open. See [updater recovery](docs/updates.md#recovery-and-retention) and [migration limits](docs/update-migration.md#rehearsal-evidence-and-limits).
- [ ] **Native Windows smoke** — launch the packaged ZIP on native Windows, pick a folder, unlock a synthetic vault, and play a short AI Browser preview with audio. Record SmartScreen, rendering and runtime issues; compilation is not a substitute. Windows 11 Pro KVM smoke: the v0.5.5 ZIP launched, the native folder picker loaded a JPEG, and a pre-registered synthetic vault unlocked and rendered in Gallery without changing its hash. The released toolbar Open dialog rejected `.pvlib`. The [split picker](src/main.rs) fix is verified in a local Windows 11 VM build: toolbar/shortcut, cancel, folder, existing vault and offline model record. Not yet released. Preview playback/audio, SmartScreen from a browser download, and physical GPU validation remain open. The packaged ONNX Runtime failed to load on the clean guest; check its Microsoft Visual C++ runtime dependencies and document or package the prerequisite before repeating the ML smoke test.
- [ ] **Native macOS profile picker** — in a real window with scratch data, test Cancel, choose a profile image, reopen to confirm persistence, then remove it and verify the face cover returns. Offscreen driver captures do not prove picker behavior.

### Other active work and follow-ups

- [ ] **Ship the [folder metadata restart fix](docs/search-and-indexing.md#folder-metadata-cache)** — the macOS synthetic run verified one HEIC backfill, no metadata task on an unchanged restart, and one refreshed entry after a source change. The local `17c383d` macOS test DMG passed strict codesign, mount/copy verification, and headless LaunchServices startup. The installed test build stopped repeating the metadata job. The follow-up source change prioritizes cached first-screen thumbnails and defers unrelated startup I/O; with 1,200 synthetic JPEGs on Mac, first sampled thumbnails went from about 10 s to 5 s. The verified `b44940e` DMG reduced the reported wait to about 8 s. The cache-first follow-up validates thumbnails before the full scan and no longer probes locked vault volumes at startup. On an M1 Max, the optimized GPUI benchmark captured the first warm image in about 0.4 s with both 1,200 and 50,000 local synthetic JPEGs. The verified `AssetVault-0.6.0-macOS-arm64-cache-first-test.dmg` is in the Mac's Downloads. Retest on the same large library after one warmup launch; do not treat the synthetic result as the real-library timing.

- [ ] **Add persistent person details** — Person cards and the full details dialog support ISO birth/optional death dates and a normalized 256×256 JPEG profile image, with human-readable lifespan/age labels and face-cover restoration after profile removal. Folder details use additive SQLite columns with serialized migrations; vault details use encrypted kind-11 records with replay, tombstones, merge and compaction preservation. **434 Linux tests with 5 ignored and 424 macOS tests with 4 ignored passed**, along with strict Linux/macOS Clippy, Windows GNU compilation, and 185 MCP client assertions on each platform. The combined Mac bundle passed strict deep codesign; executable SHA-256: `d652a784abb72f25e638b1c458ed4ee12185c7fe27404b03ff8bf411d3aa737a`. Native profile-picker invocation and affected guide JPEG regeneration remain open. **Committed on `master`; no tag or release created.**

- [ ] **Complete remaining native validation** — Linux light/dark/narrow rendering, dark Settings/editor/map/Gallery and keyboard behavior, macOS driver captures, all **26 guide images**, and exact-candidate macOS build/codesign are validated. **Still open:** native Windows GUI, real-window macOS controls and visual acceptance, native pickers/Fullscreen/Reveal, and true OS-level Reduce Motion. Offscreen captures do not prove native refraction or real-window behavior. Liquid Glass appearance/refraction refinement remains deferred unless explicitly reopened.

- [ ] **Complete the MIT release preparation** — AssetVault's own code is MIT and third-party licences are preserved. Canonical SigLIP export, guide/media provenance, deterministic playback sources, clean-recipient rebuilds and native artifact validation are complete. The maintainer elected **keep all current components** on 2026-12-23 and authorized candidate validation and conditional v0.5.4 preparation. v0.5.4 and v0.5.5 are published; remaining work is native updater and distribution follow-up. This is not independent legal clearance; documented evidence limitations remain. The maintainer is the sole reviewer/contact; no external reviewer or written response **from the maintainer** is required. **v0.5.4 and v0.5.5 tag and master pushes completed.** See [licensing](docs/licensing.md), [playback-windows.md](docs/playback-windows.md), the [model evidence review](docs/siglip-onnx/review-2026-12-23.md), the [Google/WebLI review packet](docs/siglip-onnx/webli-qualified-review-packet-2026-12-23.md), and the [unused historical request draft](docs/siglip-onnx/webli-external-review-request-2026-12-23.md).


- [ ] **Follow up the distribution and licence questions** — not a release gate: the maintainer has chosen to publish with these open. Engineering checks pass, including native updater run `51042631879` and real-application smoke run `51046366080` (329 tests, 3 ignored; artifact `17542546305`). The maintainer accepted both manual gates. The [2026-12-23 distribution review](docs/distribution-review-2026-12-23.md) found GPL-enabled default playback, incomplete notices/source delivery, stale Mac source evidence and undocumented model/guide provenance. **AppImage and its Intel dependency chain are removed from the project**; new builds run with `$APPIMAGE` set cannot self-update and are directed to the portable tarball, `.deb` or pacman package. Older AppImage binaries are not changed retroactively and require manual migration. Local and native CI removal checks pass. The selected macOS/Windows strategy is MIT with reproducible source packages; full notices are expanded; maintainer WebLI/Danbooru derived-model review and maintainer distribution review remain; no external reviewer or written response **from the maintainer** is required. Third-party evidence questions remain independent. The onnx-community converter is removed. **v0.5.4 and v0.5.5 tag and master release pushes completed; distribution follow-up remains.** AUR stays skipped.
- [ ] [Dependency review](docs/distribution-review.md): review the uncommitted ZIP and manifest-verifier upgrades, test full/core extraction on native Windows, and rerun RustSec before release. Track upstream migrations for the six current unmaintained warnings separately.
- [ ] Follow up the [isolated Mac app experiment](docs/playback-build.md) with a clean-host test, audible sync and Gallery switching, CDN coverage, release packaging and the [source inventory gaps](docs/playback-review.md): retain the [recovered GLib patch and bottle evidence](docs/macos-bottles.md), check GLib/gettext data lookups without Homebrew under a non-English locale, review HDR/ICC behaviour, and complete release build inputs, linked notices and CoreAudio patch preservation. The reduced Mac bundle also launched after the scratch libraries were removed.
- [ ] Test the [Windows Schannel/WASAPI candidate](docs/playback-windows.md) on native Windows without Wine workarounds. Check real audio, HTTPS, ICU, DLL loading and old/new updater inventories before changing CI.
- [ ] Review [Windows compiler runtime evidence](docs/windows-toolchain.md) against final link maps. Establish GCC exception coverage and notice/source obligations for the three DLLs, CRT, winpthreads bootstrap objects, Vulkan-Headers and FreeType/HarfBuzz embedded inputs. Preserve exact build and data-generation inputs before distributing.
- [ ] Repeat the [working-tree Windows transition](docs/updates.md#windows-runtime-transition-working-tree-only) on disposable native installs. Test released-client compatibility, locked DLLs, junctions, interrupted moves, PowerShell 5.1 and restoration. Verify the [v2-only migration](docs/update-migration.md) on actual released binaries and rehearse the next signed full/core upgrade after a manual full install. Client and pre-signing gate implemented; native and live CI checks pending.
- [ ] Test [private Mac playback](docs/playback-private.md) on a clean machine with no Homebrew or optional font assets. Resolve automatic Japanese fallback failure with optional fonts blocked; verify wrapping, colour fonts and shaping. [Private candidate](docs/candidate-packaging.md) played two live previews with thumbnails. Verify A/V sync and long-session teardown before promotion.
- [ ] Reconcile the [candidate multimedia catalogues, notices and source archives](docs/multimedia.md) with final link maps, repeat [native](docs/playback-build.md#native-build-comparison) and [Windows](docs/playback-windows.md#windows-rebuild-comparison) byte comparisons on independently provisioned hosts, close generated-data gaps, and repeat the [offline replacement rehearsal](docs/multimedia.md#offline-rebuild-and-replacement-rehearsal) on clean recipient machines with release signing constraints. Complete maintainer distribution review; complete Rust and native notices. Review the new full/core notice packaging, Windows runtime pins and installer checks on Windows hardware.
- [ ] [v0.5.3 follow-ups](docs/v0.5.3-readiness.md): v0.5.3 is released; remaining checks include native Windows compaction interruption and `previous.pvlib` recovery, packaged upgrades on disposable installations, advisory and redistribution review.

- [ ] Review guarded archive updates on Windows hardware: competing folder renames, junctions, restricted parent access and cleanup on failure. Confirm retry after partial publication with a disposable library.

- [ ] Review the background vault importer with native file selection, Finder drops and large real-world photo collections. Confirm cancellation, failure summaries, filtering and continuing after close/reopen. Keep the 512 MiB per-original limit visible until streaming storage is available.

- [ ] **v0.5.3 stability follow-ups** — verify vault writer exclusion, teardown and People filtering, media collisions, concurrent image conversions and macOS update exchange with disposable data. Test Windows sharing behaviour on a native host. v0.5.3 is released; these native/manual checks remain follow-ups.

- [ ] Review native Civitai video playback (libmpv) on macOS, Linux and Windows: open Videos → Play video / double-click, confirm play/pause, seek slider, ±5 s, mute, audio, landscape/vertical aspect, loading/error states, Esc closes and stops audio.
- [ ] Review Windows build on real hardware: launch from the zip, check GPUI rendering, folder/file picker, vaults, AI Browser, libmpv video playback and model downloads; confirm SmartScreen and required Vulkan runtime behaviour.

- [ ] Review Stage 10 Library status, availability menu and storage footer on macOS, including narrow windows.

- [ ] Review Stage 9 additive updates on Mac: add a preview, repeat for a no-op and confirm existing snapshots remain unchanged.

- [ ] Review Stage 8 Archive model… on Mac. Check metadata-only and preview-only archives in a disposable library, existing-folder refusal and automatic refresh. Obtain explicit approval before a live model file transfer.

- [ ] Review Stage 7 Model Library on Mac: start offline with ⇧⌘L, choose a folder, cycle snapshots, check searches, Refresh and Close folder. Check narrow windows and capture new guide screenshots after approval.

- [ ] Review Stage 6 on Mac: save metadata only and a selected preview, reopen both via Image Browser offline, check companion status, prompt copying and aspect ratio. Check Verify local file, progress, cancellation and Activity history against a disposable companion file.

- [ ] Review independent Filters on Mac. Try LoRA + Krea 2 on Models, choose different families on Images and Videos, and check that Reset and Clear affect only the current tab.

- [ ] Review Stage 5 SafeTensor file menu and native folder selection on Mac. Verify a small public download only after approval; check cancellation and SHA-256.

- [ ] Review Settings → AI Browser on Mac, including rating filters, site selection and field-specific search errors.

- [ ] Review site selection, shared image gallery, Copy all metadata and the new Activity panel on Mac. Check the media queue and cancellation with a limited transfer.

- [ ] Review model details on Mac: double-click, preview/metadata changes, copy actions, Back/Forward, panel drags and resets.

- [ ] Review [AI discovery stage 2](docs/civitai-api-capabilities.md): tab-specific searches, sort controls, cursor paging and preview loading. Live Rust catalogue and preview checks passed on Mac; Linux received HTTP 451.

- [ ] Review [AI Browser stage 1](docs/ai-browser-design.md) on Mac: distinct models, independent card sizing, version selection and media download review. No vault writes.

- [ ] Review the new AssetVault icon in the Mac Dock, Finder and About panel.

- [ ] Check Fit/1:1, ⌃⌘F vs F and unlocked vault models on Mac.

- [ ] Verify the top-right appearance toggle on Mac with the activity bar shown and hidden.

- [ ] Review the centred grid, tab-free overview, File/EXIF slide, sidebar insets and orientation on Mac. Compare a rotated photo in folder and vault views.

- [ ] Retest the dedicated Mac title bar with activity bar shown and hidden: drag blank space, double-click title, check native buttons, search and saved visibility.

- [ ] Verify the resizable panels on Mac: drag both sides with a selected photo,
      restart, double-click each divider and check View → Restore Default Layout.

- [ ] Visually verify the [design review](docs/design-review.md) changes on
      macOS in light and dark appearances.

## Next

- [ ] **Validate the [Windows WiX installers](docs/desktop-installers.md#windows-wix-msi)** — `ci/windows-installer` passed the hosted rehearsal without uploading MSI or Setup.exe. The exact CI ZIP was repackaged and passed interactive install, Start menu launch, and uninstall/reinstall in a clean Windows 11 overlay. A second overlay passed major upgrade, forced MSI rollback, downgrade rejection, and side-by-side portable and user-data integrity. A third Windows 11 overlay verified quiet upgrades with the GUI running or `libmpv-2.dll` locked; Restart Manager closed the blocker in both cases and no reboot was needed. The upgraded app launched from Start under a separate non-admin account. Repeat these checks with the exact signed release candidate. Follow the [Windows installer release checklist](docs/windows-installer-release.md): close the WiX notice and payload licence items, sign and timestamp with the authorised publisher, and test a browser download before publication.
- [ ] **Submit the [Microsoft Store package](docs/microsoft-store.md)** — the MSIX builds and opens as the Store edition without the AI Browser. Still needs a Partner Center account and identity, the App Certification Kit, a privacy policy and Store screenshots.
- [ ] **Validate the [macOS DMG](docs/desktop-installers.md#macos-drag-and-drop-dmg)** — a local macOS drag-and-drop DMG around the full v0.6.0 app passed read-only mount, byte-for-byte copy, and headless LaunchServices checks after ejecting the image. Still test Finder drag-and-drop, visible launch and signed updates after copying, and Developer ID signing, notarization, and Gatekeeper on a clean Mac. Preserve ZIPs and updater routes for portable installs.
- [ ] Finish third-party MCP acceptance before expanding the tool surface. Cover large libraries, non-UTF-8 paths, disconnects during mutations, and clients with and without elicitation. Pi 1.11.0 acceptance is implemented on `master`; **Pi 1.12.0 also passed 637 assertions on the final Linux binary** (`/tmp/assetvault-staged-pi-linux.json`). **Local 2026-12-27 checkpoint:** the official Python MCP SDK 1.30.0 passed **283 assertions against each published v0.6.0 core binary on Linux and macOS**, with verified archive/manifest hashes and signatures, explicit released-versus-current `root` behavior, elicitation accept/cancel/decline, encrypted persistence, concurrency, and clean reconnect/writer-lease release. See [the MCP test evidence](docs/mcp.md#tests-and-synthetic-evidence). **Large-library read/search/metadata acceptance:** `scripts/test-mcp-large-library.py` passed **121 assertions per published Linux/macOS binary** and **122 per fixed current-development binary** over 1,200 synthetic images, with complete bounded partitions, unique IDs, exact search, concurrent EXIF reads, and unchanged originals; timings are non-SLO. Large-library mutations, active-mutation disconnects, and additional clients remain open. **Non-UTF-8 full raw-path fix:** implemented and validated; see Done (recent). Published 0.6.0 remains affected, and no published release contains the fix. Updater rehearsals are tracked under [Next-release acceptance](#next-release-acceptance).
- [ ] **Design MCP source and vault lifecycle tools** — using the [capability boundaries](docs/mcp-capabilities.md#future-work-not-current-features), distinguish launch-time root allowlisting from adding a GUI source. Define explicit consent, canonical root containment, duplicate/removal behavior, create-vault destination selection, new-password elicitation and confirmation, cancellation, failure atomicity, and writer-lease handling. Do not accept arbitrary client paths or password tool arguments.
- [ ] **Design richer MCP EXIF and caption editing** — specify a versioned field allowlist beyond capture time/camera/aperture/ISO/focal length, including sensitive GPS/device/serial redaction and unreadable/oversized behavior. Define caption editing for folder sidecars and encrypted vault records, conflict handling, and regressions proving internal concepts and original bytes remain preserved.
- [ ] **Design consented MCP previews and imports** — require explicit per-operation consent; define MIME/byte/dimension limits, application-level job IDs/polling/cancellation, hidden-item and symlink exclusion, original-hash verification, and encrypted-vault plaintext/temp-file protections. Decide whether independent sidecar sessions suffice before adding any live GUI dependency.
- [ ] Regenerate affected guide JPEGs and provenance for the recent source menu/progress, Insights, DATE, People, persistent person-details and individual face-removal changes; keep native-picker captures separate from GPUI app-content captures. The separate [README platform galleries](docs/screenshots/README.md) do not replace these in-app guide images.
- [ ] Review single-frame video delivery during rapid seeks and clip switches, and vault scan retries during imports and source changes. Automated stall and failed-write tests added.
- [ ] Review manual face edits in a disposable vault: retry inline naming after failure, cancel and restart a Gallery correction, and measure memory and UI latency during a large multi-photo merge.
- [ ] Review destination-aware tracking and separate sidecar warnings in Activity with an approved small transfer. Check legacy history, removed files, changed folders and sorted outputs. Consider explicit sidecar-only repair.

- [ ] **Face recognition phase 3b — GPU runtime packaging & settings** — verify CoreML (GPU/ANE) on-device with `ASSETVAULT_FACE_BACKEND=gpu|ane` and benchmark; bundle a DirectML/WinML-enabled ORT runtime for Windows and an OpenVINO/CUDA option for Linux; Settings status is done, add interactive backend selection if desired.
- [ ] **Face recognition later polish** — person search syntax, Activity-panel scan job integration/logging, encrypted-vault rescan/refresh controls, and merge/split refinements.

- [ ] Design folder-local favourites and named collections, with explicit persistence and privacy controls. Keep organisation separate from portable model snapshots.
- [ ] Plan opt-in duplicate detection using verified file contents, not reported hashes alone.

- [ ] Verify a small, explicitly limited folder transfer separately from preview browsing; check transient provider errors and retry UX.
- [ ] Extend Activity beyond folder media jobs and design portable manifests before adding a vault destination. Review streaming, lock revocation and `.pvlib` compatibility first.

- [ ] **Vault management UI** — remove items from a vault, change password,
      export/decrypt a file back out (format/compaction APIs exist in
      `src/vault/`).
- [x] **Folder watcher** — add a file-notification backend and auto-refresh
      the grid when the open folder changes on disk. The previously unused
      direct `notify` dependency was removed during review cleanup.
- [ ] **Inspector** — copy affordances. See the [review](docs/design-review.md#delivery-order-and-acceptance).
- [ ] **Vault privacy** — audit session and cache lifetimes before implementing
      explicit and automatic lock controls.

## Later / Ideas

- [ ] Retest Escape dismissal for the [Open chooser](src/main.rs:2474) on a Linux desktop with a window manager. The GPUI fallback chooser stayed open on Escape in Xvfb, but its Cancel button dismissed it. The native Windows prompt dismissed on Escape.
- [ ] Give the [Windows Start menu shortcut](scripts/package-windows-msi.py) the AssetVault icon instead of the generic app icon. Console-free GUI launch and piped MCP were verified separately.

- [ ] **Define MCP People/face and destructive-operation boundaries** — before considering face scans, person rename/merge/removal, asset deletion, compaction, or password changes, specify root/hidden/cross-root cluster semantics, explicit consent, recoverability, cancellation, and original-photo preservation. The current [MCP exclusions](docs/mcp-capabilities.md#capability-matrix) remain unchanged until then.
- [ ] **Evaluate MCP core extraction and live GUI IPC** — after sidecar acceptance, decide whether to extract a UI-independent `assetvault-core` and whether independent sessions suffice. Any live bridge must be opt-in, local, token-protected, and guarded against Host/Origin/DNS rebinding. Evaluate MCP 2.x only after real client support exists, using application-level job IDs/polling because 2.x removed native tasks.
- [ ] **Investigate dropdown Escape dismissal under the Linux GPUI driver** — both the existing toolbar New menu (`src/main.rs:4097`) and the new sidebar menu (`src/source_tree.rs:67`) remain open after driver Escape, while click-outside dismissal works. This is pre-existing framework/driver behavior, not a regression from the sidebar change.

- [ ] **Navigation pane** — design a unified pane for switching between Image Browser, AI Browser, People, Library and Settings, including keyboard navigation, clear current-location state, compact/narrow layouts and interaction with the existing Activity rail.

- [ ] Complete the remaining [2026-12-23 design review](docs/design-review-2026-12-23.md) follow-up: native-panel and native Windows GUI rendering reviews, populated native-picker Library flows, real-target updater scenarios, true OS-level Reduce Motion, and the full guide-image refresh. Linux rendering and dark-surface/keyboard checks are complete. The responsive/layout, Activity, metadata, long-name, People, and map fixes are implemented locally and await maintainer review.

- [ ] **Harden `src/video.rs` libmpv FFI** — fuzz/ASAN the `render_frame` size/pointer math against malformed video dimensions (16 unsafe blocks, riskiest surface). See [review](docs/review-2026-12-21.md).
- [ ] **Split `src/main.rs` (6,100 lines)** — extract app-state/workspace wiring to improve reviewability.
- [ ] **Derived tag persistence (deliberately deferred)** — decision recorded in [docs/semantic-tags.md](docs/semantic-tags.md): semantic/Danbooru tag results stay session-memory-only; do not persist them in folders or vaults unless tag search/instant-restart requirements justify a model/vocabulary-hash cache. Face clusters/embeddings remain encrypted-persisted in vaults.

- [ ] **macOS Dock Tile Plug-in (potential feature)** — `.docktileplugin` bundle in `Contents/Library/DockTile/` implementing `NSDockTilePlugIn`, loaded by the Dock when AssetVault is not running, for persistent badge state and/or a Dock menu. Only worthwhile if a background helper/daemon continues work while closed; in-app `NSDockTile` badge (active/queued Activity count) is implemented now.
- [ ] [Workspace navigation and movable toolbars](docs/design-review.md#follow-up-multiple-workspaces):
      image browser, Civitai viewer/archive and 3D printing asset manager.

- [ ] **Avoid the `sips` temp file for vault HEIC/AVIF imports** — decodes go
      through macOS ImageIO via `sips`, which needs a file; the temp dir is
      private (0700) and short-lived but a memory-based ImageIO call (objc2)
      would remove the plaintext window entirely. See `src/media/thumb.rs`.
- [ ] Plan [encrypted metadata indexing](docs/search-and-indexing.md) after background task controls. Keep it distinct from filename search.
- [ ] **Wire up semantic search** (`src/media/embedding.rs`) — module ported
      from the iced viewer; needs an embedding backend.
- [ ] **Higher-detail map data** — Natural Earth 1:110m (coastlines/countries)
      is embedded; 1:50m or 1:10m land would look sharper at low zoom spans.
      Optional: labels (country/city names) or a full-screen pinch zoom.
- [ ] **Multi-select** in the grid + batch actions (add to vault, reveal in
      Finder, copy paths).
- [ ] **Context menus** on grid cards and folder/vault rows (reveal in Finder,
      copy path, remove from vault, open in default app).
- [ ] **Map pin click in grid** — clicking the pin could open the map overlay
      directly (currently only the metadata mini-map is clickable).
- [ ] **Vault item EXIF/AI/GPS cache persistence** — currently recomputed on
      every unlock (in-memory only by design; could store an encrypted sidecar
      inside the vault).
- [ ] **THM / sidecar thumbnails** and other formats (e.g. JPEG XL, PSD previews).
- [ ] **Drag folders onto the window** (only file drops onto a vault grid are
      supported; folders are added via Open).

## Done (recent)

- **Full non-UTF-8 raw-path identity and search fix** — replaced lossy path identity with raw Unix bytes / Windows UTF-16 units and added reversible display escapes (`§` → `§_`, invalid bytes → `§xNN;`, unpaired UTF-16 → `§uNNNN;`). Search, metadata, keyword sidecars, favorites, hidden paths, People, folder cards, and the core GUI name filter now distinguish raw paths; ordinary valid UTF-8 keys remain compatible. Unambiguous legacy keys resolve in memory without read-only writes, ambiguous/conflicting legacy state fails closed, and GUI legacy aliases prevent old hidden entries becoming visible. Final Linux binary `23368dfa08d45c195b8ff462a9e9f44f3ab021a01479e6f5924204fe1474b989`: **445 Rust tests / 7 ignored**, **87 non-UTF-8 assertions**, **283 official**, **122 large-library**, **187 independent**, and **637 Pi 1.12.0 assertions**. Final Mac binary `548674741789ad116e728c3a1d0aec2a3bc9597722c4f849700202b83746f053`: **431 Rust tests / 10 ignored**, **283 official**, **122 large-library**, and **187 independent assertions**; APFS invalid-byte fixtures explicitly skipped with Errno 92. Strict Clippy passed on both; the no-link Windows test check passed, while a full Windows link was blocked by missing `libmpv`. **Published 0.6.0 remains affected; no release contains this fix.** Evidence: `/tmp/assetvault-staged-nonutf8-linux.json`, `/tmp/assetvault-staged-full-test2.log`, and `/tmp/assetvault-staged-full-mac.log`.

- [x] **Complete individual face-removal UI validation** (2026-12-25) — made Gallery face boxes reliably targetable and added an immediate confirmation toast. Linux and exact-Mac-bundle drivers verified assigned first/last-face and unnamed-detection removal, menu contents, overlay and People refreshes, person-detail cleanup, scan-marker retention, encrypted reopen/restart behavior, and byte-identical original photos. Added reproducible folder/vault drivers, synthetic fixtures, and encrypted-state verification. **434 Linux tests with 7 ignored and 424 macOS tests with 6 ignored passed**, along with strict Linux/macOS Clippy, Windows GNU compilation, and exact-Mac deep codesign. **Committed on `master`; no tag or release created.**
- [x] **Harden MCP interoperability and document capabilities** (2026-12-25) — removed the absolute `root` field returned by published 0.6.0 and added regressions proving source responses disclose no absolute paths. Added real Pi CLI/SDK/low-level acceptance in `scripts/test-mcp-pi-client.py` and `.mjs`: **637 Pi assertions and 185 independent-client assertions passed on each platform**, covering read-only/mutation behavior, structured results, concurrency, elicitation, persistence, writer-lease release, and disconnect cleanup. Pi 1.11.0's built-in extension lacks elicitation UI; its low-level client passes with an explicit masked handler. Added [the capability guide](docs/mcp-capabilities.md) and roadmap tasks for source/vault lifecycle, richer EXIF/captions, previews/imports, People/destructive boundaries, and GUI IPC. **434 Linux tests with 7 ignored and 424 macOS tests with 6 ignored passed**, along with strict Clippy, Windows GNU compilation, and exact-Mac deep codesign. **Committed on `master`; no tag or release created.**

- [x] **Publish AssetVault 0.6.0 with MCP automation** (2026-12-25) — added the headless MCP 2025-11-25 stdio server with eight allowlisted source/search/metadata/People/favorite/keyword/vault-session tools, explicit mutation opt-in, hidden-item exclusion, password elicitation, and an independent Python JSON-RPC client. **421 Linux tests with 5 ignored, 411 macOS tests with 4 ignored, and 185 versioned client assertions on each platform passed**. Strict Linux/macOS Clippy, Windows GNU compilation, all 38 offline checks, and exact Mac deep codesign passed. RustSec found no vulnerabilities and retained six known warnings. Notices are complete at **854 package versions / 516 unique texts / zero unresolved**. Commit `99c0288275a6474e85b9de00280cc532a393bb8a11fba6f80c5c8430bce41a5c` and tag `v0.6.0` were pushed; workflow **51781496268** succeeded. Release **497301849** published **22 byte-verified assets** at <https://github.com/rowlandwatkins/assetvault/releases/tag/v0.6.0>; all sidecars, exact manifest routes, and signature verified. Manifest SHA-256: `1765403bb4e89920c127232a24f5b8dfb34eabb03e820dee3295396c7eaa866f`. Native acceptance, third-party MCP client acceptance, and documented distribution/legal limitations remain.

- [x] **Add People empty and defined states** (2026-12-24) — confirmed-empty **No People** rows, stable folder/vault person filters, the exact **No People Yet** workspace empty state, and shortcut-safe modal/inline renaming. Folder scan completion refreshes stale People indexes. **416 Linux tests with 4 ignored and 406 macOS tests with 3 ignored passed**, strict Clippy, Windows GNU compilation and exact Mac deep codesign passed. **Committed as `cc0d9de`.**

- [x] **Add EXIF-backed DATE categories** — DATES now contains **No Date**, **On This Day**, **2000s**, **2010s**, and **2020s**, filtering the current folder or unlocked vault by EXIF capture date rather than filesystem timestamps. Valid metadata-free images are distinguished from unreadable and not-yet-loaded items; On This Day uses the current month/day over the current year and previous four years. Folder dates cache by canonical path and vault dates by item ID with generation-checked background refreshes. **416 Linux tests with 4 ignored and 406 macOS tests with 3 ignored passed**, strict Linux/macOS Clippy and Windows GNU compilation passed. Synthetic folder and encrypted-vault flows passed on Linux and the exact Mac bundle at full and narrow sizes in light/dark themes, including empty-state reset and unreadable reporting. Final Mac bundle SHA-256: `6e8fea2f1fa77710e7116d9583764a8403358579dfde071fd1c35b778e2bf7ad`; strict deep codesign passed. Guide JPEGs still need regeneration for the new rows. **Committed as `7ab96a5`; no push or CI.**

- [x] **Review the library Insights page locally** — added **Insights** directly beneath **All Items**, keeping the existing source panel and bottom controls. The page aggregates every open folder and unlocked vault into total/photo/video/favorite cards, EXIF capture-date coverage, photo-only peak hour/day/month/year, and hourly, weekday, calendar-month, and yearly charts, plus an On This Day five-year photo-anniversary list. **Photography Style** adds two-column EXIF aperture/ISO/focal-length bucket rows with missing-value coverage, **Cameras Used** adds an inline top-five EXIF camera ranking, and **Faces** adds centered with/without/maximum cards plus common face-count rankings. Face cards distinguish current zero-face scans from unscanned, stale and unavailable photos; folder indexes are read-only and encrypted vault bundles load in the background. Each chart is an independent `ChartView` entity, so hover updates no longer notify and repaint the whole app. Columns select the new bar directly on mouse move and only leaving the whole plot clears focus, avoiding a clear/redim frame pair. A 120 ms opacity transition keeps the active bar fully opaque and fades siblings to 25%; exactly one rounded, shadowed bubble above the active bar shows its period and photo count. Reserved bubble space keeps bar geometry fixed, and immediate bubble visibility prevents old/new bubble ghosting during rapid movement. Other charts are unaffected and pointer exit restores every bar. Locked vaults are excluded, hidden items are included, and missing dates are reported rather than estimated. **411 Linux tests with 4 ignored and 401 macOS tests with 3 ignored passed**, strict Linux/macOS Clippy and Windows GNU compilation passed. Synthetic Linux 1200×800 and 760×600 flows plus the exact-final macOS bundle verified the reference-style rows and cards, exact EXIF buckets, top-five camera ordering, current/zero/stale/unscanned face states, light/dark rendering, Refresh, and unchanged folder-index hashes. An encrypted-vault regression covers real face bundles and EXIF through aggregation. Existing chart hover, navigation and bubble behavior remains covered. Guide JPEGs still need regeneration for these new sections. Final Mac bundle SHA-256: `fb82320e26696d9ddafe65ce9234d97d6d6dc1a46f08cf6476d930347f395860`; strict deep codesign passed. **Committed as `ec1edd5`; no push or CI.**

- [x] **Add selected-source progress indicator** (2026-12-24) — added a circular percentage ring opposite the navigation **+**, using exact per-source counts for folder metadata/thumbnail processing and selected-vault imports, with accessibility details and idle/outside-Browser hiding. Final validation: **394 Linux tests with 4 ignored and 384 macOS tests with 3 ignored**, strict Linux/macOS Clippy and Windows GNU compilation. Synthetic Linux and macOS bundle runs verified 0% → 33% → 66% and idle hiding. The ring was reduced to 19 px / 19.5 px, fitting the existing 20 px button row without increasing footer height; the rebuilt Mac app passed strict deep codesign. Vault batch progress has regression coverage; no end-to-end vault-import capture was available. **Local only; no push or CI.**

- [x] **Add compact navigation creation menu** (2026-12-24) — replaced **+ Add Folder** with an icon-only **+** and the exact requested items/dividers. **New Source…** retains the existing-directory picker; the other four items are disabled placeholders. Driver checks on Linux and macOS verified labels, order, disabled states, dividers, and click-outside dismissal. The native picker was not invoked, and existing guide images still need regeneration. **Local only; no push or CI.**

- [x] **Publish AssetVault v0.5.5** (2026-12-24) — bumped `Cargo.toml`/`Cargo.lock` to **0.5.5**, updated the full release documentation, pushed commit `09d69f97bba87e001ca7e4fe2ad1e172516b85d90636637ca07b51075750dde3` to `master`, and pushed annotated tag `v0.5.5`. Local validation passed **390 Linux tests with 4 ignored**, **380 macOS tests with 3 ignored**, strict Linux/macOS Clippy, Windows GNU compilation, all **38 relevant offline checks**, and macOS strict deep codesign; RustSec reported no vulnerabilities with six known maintenance warnings. Release workflow **`51636716306`** completed successfully across macOS, Windows, Linux, Arch Linux and Windows playback sources. Published release ID **496458293** with **22 byte-verified assets** at <https://github.com/rowlandwatkins/assetvault/releases/tag/v0.5.5>; every checksum sidecar, exact three-route v2 manifest and its Ed25519 signature passed independent verification. Native acceptance and documented distribution/legal evidence limitations remain explicit.

- [x] **Animate section collapse/reveal and SOURCES list changes** (2026-12-24) — app-owned section headers drive 180 ms height/opacity transitions while each section has its own child Tree and focus handle. Disclosure arrows appear only on header hover, right-aligned and direction-aware. A shared app-owned `TransitionState<f32>` animates visible source count so additions grow and removals shrink rows and container height together; outgoing rows remain mounted briefly with stale-timer cancellation and Reduced Motion support. **390 Linux tests and 380 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. Xvfb and macOS captures verified intermediate collapse/expansion/removal heights, keyboard reversal, folder addition from 8→28 px, and vault privacy. The temporary remote add shortcut was removed and the exact committed source rebuilt with strict codesign. **No push or CI.**

- [x] **Add a dedicated no-sources empty state** (2026-12-24) — when no folders or vaults are open, SOURCES now emits no child rows or placeholder/Open… actions. The main empty state reads **Add a Source to Get Started** with an **Open Source** button and folder-or-vault guidance. Existing empty folders retain **This folder has no images** and **Open Folder**, and bottom **+ Add Folder** remains available. **389 Linux tests and 379 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI verified both empty states and exactly eight remaining Tree rows with no SOURCES children. **No push or CI.**

- [x] **Auto-reveal Sources when folders or vaults are opened or added** (2026-12-24) — explicit open/add actions now leave Gallery or other workspaces, return to Image Browser, cancel temporary narrow-window inspector displacement, set `collapsed = false`, save display preferences, and rebuild the Tree so Sources animates open with the item selected. Startup alone still preserves a collapsed preference. **389 Linux tests and 379 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI verified folder opening from the manager and vault unlocking after collapsing Sources mid-prompt, including persisted preferences and selected rows. **No push or CI.**

- [x] **Fix Library and Sources headers at the leading edge** (2026-12-24) — initially removed dropdown chevrons and reserved toggle slots to align headers at the leading edge, then restored collapsing with right-aligned hover-only disclosure arrows in the animation follow-up below. Folder rows retain `FolderOpen` icons and vault rows retain locked/unlocked `LockKeyhole` icons. **388 Linux tests and 378 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. Zoomed captures and accessibility checks confirmed alignment and correct folder/vault icons. **No push or CI.**

- [x] **Align the navigation panel with GPUI-kit Tree** (2026-12-24) — replaced manual Library/Sources rows with a Tree model and depth-based indentation. All headers are left justified with one consistent style; children share an indented style with inline icons and labels. Added disabled **DATES**, **PEOPLE**, and **PLACES** placeholders for later categorisation. Stable IDs preserve selection and rebuilds are deferred until after click dispatch. **387 Linux tests and 377 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI and zoomed captures verified alignment, folder/vault filters, hover close actions, empty states and keyboard selection. The fixed-header follow-up is recorded above. **No push or CI.**

- [x] **Prototype the grouped Library/Sources navigation panel** (2026-12-24) — kept the Activity rail and prototyped grouped **Library** and **Sources** sections, later simplified to fixed always-expanded headers. Library provides **All Items**, **Favorites**, and **Hidden** smart filters with accessible selected states; Sources retains folder/vault rows, and **+ Add Folder** remains visible when collapsed. All Items clears search/People restrictions, Favorites uses folder paths and encrypted vault stars, and Hidden is a dedicated filter independent of Show hidden images. **385 Linux tests and 375 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI verified folder/vault filter results, immediate favorite updates, encrypted persistence, accessible buttons, and both section states across relaunch. **The native Add Folder picker remains a native-acceptance item; no push or CI.**

- [x] **Add numbered Activity-rail keyboard navigation** (2026-12-24) — ⌘1 Image Browser, ⌘2 AI Browser, ⌘3 People, ⌘4 Settings, ⌘5 User Guide and ⌘6 Light/Dark now follow Activity-rail order in the Browser context. ⌘1 preserves the icon’s press-again Sources toggle, ⌥⌘S remains available, vault prompts stay protected, and Gallery number-key zoom controls are unchanged. Numbered navigation dismisses stacked palette/Settings/Guide modals. **384 Linux tests and 374 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI verified every destination, modal dismissal, appearance toggles, Sources show/hide and Gallery zoom behavior using the loopback AI fixture. **No push or CI.**

- [x] **Scope context menus to image cards and add persistent hidden-image controls** (2026-12-24) — secondary-click menus now attach only to Image Browser folder/vault cards, never the grid background. Cards offer Open, Hide/Unhide, Reveal (folders), Copy Path/Copy Item Name, Command… and the existing folder/vault actions. Folder hides persist as canonical paths in `inspector.json`; vault hides use encrypted `assetvault:hidden` concepts with no plaintext marker or filenames. Settings → Show hidden images defaults off and survives Restore Default Layout. The palette now opens with ⌘C in the Browser context while text Copy/Paste still works. **384 Linux tests and 374 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI verified folder/vault Hide/Unhide across relaunch, counts, Open, clipboard contents, and encrypted-vault privacy. **Reveal and native pickers still need native acceptance; no push or CI.**

- [x] **Add the Image Browser right-click menu and live command palette** (2026-12-24) — right-click on Image Browser image cards (and Shift+F10) offers Command…, Add Folder…, Manage folders, New Vault…, Open Vault… and Fullscreen. Command… opens with ⌘C on macOS or Ctrl+Shift+P elsewhere and provides live case-insensitive/fuzzy filtering, ↑/↓ selection, Enter and Escape. Add Folder uses an existing-directory picker, Open Vault validates `.pvlib`, and Manage folders supports Open/Remove/Done without deleting disk files. **382 Linux tests and 372 macOS tests passed**, strict Linux/Mac Clippy and Windows GNU compile passed. GPUI verified card menus, filtering, keyboard flow, manager Open/Remove/empty states and shortcut dismissal. **Native pickers and real-window Fullscreen still need native acceptance; no push or CI.**

- [x] **Fix Liquid Glass root-surface opacity** (2026-12-24) — found that `WindowStateHost` was painting an opaque theme background over the correctly positioned native Glass host. The Base Root style now becomes transparent only while Glass is active and restores the original theme surface when disabled or when leaving Image Browser. **379 Linux tests and 369 macOS tests passed**, strict Linux/Mac Clippy and Mac build/strict codesign passed. GPUI alpha checks verified the 336 px navigation region, opaque People/content, restoration on return, a 238 px region at 760 px, relaunch persistence, dark mode, and byte-identical off-state restoration. **Real-window refraction still needs maintainer visual acceptance; offscreen captures omit the native underlay. No push or CI.**

- [x] **Move SDR badges to the top-left of folder and vault cards** (2026-12-24) — SDR now occupies the top-left at `(4, 4)`; AI remains visible and stacks at `(4, 24)` when both are present, while HDR stays below the format badge on the right. Shared partitioning covers compact-card and format-preference behavior. **379 Linux tests and 369 macOS tests passed**, strict Linux/Mac Clippy and Mac build/strict codesign passed, and GPUI verified SDR, HDR, AI+SDR and AI+HDR in both storage modes using synthetic HEIC fixtures and a disposable four-item vault. **No push or CI; maintainer review remains.**

- [x] **Refresh all 26 guide images and complete the interrupted Mac captures** (2026-12-24) — verified the dark map/editor frames and reviewed a complete 26-frame contact sheet plus targeted full-resolution checks. Regenerated every 900×600 JPEG and all capture/inventory hashes. **379 Linux tests and 369 macOS tests passed**, all 38 relevant offline checks passed, and refreshed Mac build/strict codesign passed. Provenance records the temporary About-only keybinding, its removal and the restored-source build; the in-app Guide thumbnail limitation is explicit. **No push or CI.**

- [x] **Apply 47 compatible Rust dependency updates** (2026-12-23) — updated `gpui-kit` 1.0.0→1.1.0, `rustix` 1.1.6→1.1.7, `tokio` 1.54.2→1.55.0, `zip` 9.10.0→9.10.1, and compatible transitive packages. Full suite passed **343 tests with 4 ignored**, clippy passed, and Cargo audit reported no vulnerabilities with six unmaintained warnings. Regenerated dependency inventory (**827 versions**) and notices (**496 unique texts, zero unresolved**). Major/version-line updates remain deferred; see [the dependency review](docs/dependency-updates-2026-12-23.md).

- [x] **Publish AssetVault v0.5.4** (2026-12-23) — pushed commit `5aa36a2330fda556bd140814345f676374135d1cc2f7dbef0ce56e9af7e97085` to `master` and annotated tag `v0.5.4`. Candidate Windows/macOS CI passed. After the release workflow’s directory-upload failure, fixed regular-file publishing and added the macOS source archive, regenerated and verified the signed manifest, and published release ID **494780273** with **22 byte-verified assets** at <https://github.com/rowlandwatkins/assetvault/releases/tag/v0.5.4>. Both source archives passed recipient tests and **580/580 macOS checksums**. Documented evidence limitations and native updater follow-ups remain.

- [x] **Capture 53 screens and complete an aesthetic/design review** (2026-12-23) — captured curated app-owned screens with the macOS GPUI driver using scratch homes and synthetic fixtures only. Added 53 hashed 900×600 JPEGs, six contact sheets, `assets/design-review-2026-12-23/manifest.json`, and [the design review](docs/design-review-2026-12-23.md). Main finding: the default 760 px layout is cramped; hiding panels improves it. Also documented metadata density, Activity wording, long names, and native-panel/Windows/Linux coverage limits. **No personal data or public downloads; no design changes implemented.**

- [x] **Prepare the v0.5.4 release candidate** (2026-12-23) — bumped AssetVault to **0.5.4** in `Cargo.toml`/`Cargo.lock`, updated current release/migration documentation and version pins, and fixed the pre-existing dark-mode image link in `docs/user-guide.md`. Validation passed: **343 Rust tests with 4 ignored**, clippy, **5 WebLI + 7 guide + 10 candidate + 5 manifest + 4 migration + 6 toolchain + 1 Natural Earth** checks, relative links, and Cargo audit with no vulnerabilities and six unmaintained warnings. **Candidate only; tag waits for CI and final artifact acceptance.**

- [x] **Clarify cross-platform positioning in the main README** (2026-12-23) — the opening now explicitly describes AssetVault as a **cross-platform application** for **macOS, Windows, and Linux**, replacing the macOS-only wording. Relative-link and diff checks passed. **No push.**

- [x] **Record maintainer keep-all disposition and authorize candidate validation** (2026-12-23) — maintainer elected to keep SigLIP/WebLI, WD/Danbooru, tag CSV, playback, and other current components; authorized technical candidate validation and conditional v0.5.4 preparation. Recorded in `source-pins.json` with `release_approval: null`. This is not independent legal clearance or approval to tag/push; documented evidence limitations and final artifact gates remain. **No push.**

- [x] **Record maintainer-only review/contact decision** (2026-12-23) — the maintainer confirmed they are the sole developer/reviewer/contact and no external reviewer or written response **from the maintainer** is required. Marked the former maintainer-review request as an unused historical draft and removed that step from active gates. Third-party rights/evidence questions remain independent. This is a process decision only, not legal clearance or release approval; substantive distribution and final-artifact checks remain maintainer-owned. **No push.**

- [x] **Deepen Google/WebLI evidence and prepare the external request** (2026-12-23) — pinned *CLIP the Bias* and *No Filter* plus abstract/version records, added normalized verbatim excerpts for the canonical card, SigLIP 2 paper, PaLI datasheet and filtering papers, and prepared a **DRAFT, UNSENT** reviewer/Google request. The datasheet's 2021–2022 collection, no-ethical-review and refreshable-version statements sharpen but do not close the exact-snapshot gate. Candidate archives passed **5 WebLI + 7 guide + 10 candidate tests**, **242 Windows/410 macOS file comparisons**, and **580 macOS checksums**. **No request, response, external approval, tag or push is recorded.**

- [x] **Complete the Google/WebLI engineering follow-up** (2026-12-23) — added a qualified-review packet with grantor/Apache/jurisdiction questions and an explicitly pending external-approval record; retained 12 hash-pinned primary sources; distinguished the earlier PaLI/WebLI paper from the SigLIP 2 paper; and corrected recipient vocabulary wording. Both source archive pairs passed 4 WebLI, 7 guide and 10 candidate tests, all **574 macOS checksums**, and native notice regeneration. Full Rust suite passed **343 tests with 4 ignored**. **HOLD remains: no external reviewer, target jurisdiction, approval decision, or exact WebLI snapshot confirmation is recorded. No push.**

- [x] **Complete the current distribution/model engineering review** (2026-12-23) — added raw WD and Big Vision source evidence, explicit per-file modification/attribution notices, corrected recipient links, and repaired both deterministic source packagers. Extracted archives passed all guide/candidate tests, all **558 macOS checksums**, and byte-identical native notice regeneration. Full Rust suite passed **343 tests with 4 ignored** and clippy passed. **HOLD remains for qualified distribution/legal sign-off, WD chain-of-title and tag-compilation review, and final native application artifacts. No push.**

- [x] **Restore MIT licensing and repair guide examples** (2026-12-23) — restored MIT project metadata and optional source information, preserved third-party licences, made the source-offer gate optional while keeping notices mandatory, regenerated stale PNG/STL examples and their manifest, restored over-broad documentation deletions, and corrected the Danbooru grant direction. **343 Rust tests, 7 guide tests, 10 candidate tests, 5 manifest tests, 4 migration tests and 6 toolchain tests pass. No push.**


- [x] **Replace the opaque SigLIP converter and validate canonical exports** (2026-12-22, commits `7900ab5`, `7054961`, `e255cd5`) — added a hash-locked canonical exporter and independent validator; repeated Linux and Apple Silicon model exports are byte-identical, while label regeneration is deterministic per platform and within numerical tolerance. The reviewed `labels.bin` is unchanged. WebLI/Danbooru evidence and limitations are packaged in `docs/siglip-onnx/`; qualified dataset/derived-model review remains separate. macOS `51197358313` and Windows `51200322595` each passed **333 tests with 3 ignored**, with Windows smoke PID 6092. Final archives: Windows `d409b473647369e90d76ffc075d5738e35246e8fc074662d9beb406adca11135`, macOS `2c40cdcf730b29ec6209992ef692be24a0a38cd72bba9020371249bcbffd4310`; the CI Windows archive is byte-identical to local. **No release tag or master push; this is not legal clearance.**


- [x] **Complete final native and exact-artifact validation** (2026-12-22, artifact commit `10c97c4`) — Windows `51184822772` and macOS `51184822781` each passed **333 tests with 3 ignored**. Windows native smoke PID 4236, application artifact `17601103646` and playback/source artifact `17602615317` passed; macOS artifact `17601077239` passed strict codesign and independent verification of all 51 UUIDs, 42 formula records and original bottle hashes. The CI Windows source archive is byte-identical to local `63b7052aaa8dfa943ac8fcd7a253cbc6e4c9b9eac0ee6db0c31901136531c290`; both extracted source archives passed all guide/map tests, SHA256SUMS and notice generation. **Qualified distribution review remains; no release tag or master push.**


- [x] **Rebuild the recipient application from a clean export** (2026-12-22, `af6cac1`) — the clean `git archive` matched all 164 Windows and 330 macOS Git-sourced files in the final deterministic archives. It passed **343 Rust tests with 4 ignored** and built the full release binary offline. Recipient fetch scripts produced every pinned model/runtime hash; real face detection scored **0.948** and semantic inference passed. Final native CI and qualified distribution review remain separate.


- [x] **Replace guide and model provenance assets** (2026-12-22, commit `b383322`) — reviewed and hash-pinned all 26 guide JPEGs; replaced ten AI/People captures with original synthetic/programmatic media and fictional loopback metadata; recovered all 20 original PIL/sips examples (19 byte-identical, 3MF entries identical); added official Aileron CC0 evidence; replaced the copied vocabulary with an original deterministic 140-label list; and made Natural Earth regeneration byte-identical. Expanded packaged notices and both deterministic source archives (Windows `63b7052aaa8dfa943ac8fcd7a253cbc6e4c9b9eac0ee6db0c31901136531c290`, macOS `c87bb5c39976499f45bfbf74ac6656415448ee4c5ad94e63f59ada653bfa990d`). **343 Rust tests passed with 4 ignored**, zero clippy warnings, 6 guide + 1 map tests, 9 portable PowerShell scenarios with 4 native-only skips, Mac 698 MB strict codesign/all 51 UUIDs, and fresh Debian/pacman checks passed. **ONNX conversion/WebLI/Danbooru rights remain HOLD; no release tag or master push.**


- [x] **Drop AppImage completely** (2026-12-22) — deleted `scripts/package-appimage.sh` and `packaging/AppRun`; removed release build/upload steps and squashfs/patchelf dependencies; added a CI artifact rejection guard. New builds run with `$APPIMAGE` set show a discontinuation/migration message, cannot check/download updates, and link to supported Linux downloads. Existing v0.5.3 binaries are not changed retroactively; their users must stop using the built-in updater and migrate manually. Current docs list only portable tarball, `.deb` and pacman. **340 Linux tests passed with 4 ignored**, zero clippy warnings, Windows target check/actionlint/updater/package tests passed, fresh `.deb` and pacman builds passed, and the Mac release build passed strict codesign. The legacy Settings message/button was also verified with the GPUI driver under Xvfb. Native CI passed: macOS run `51052912215` (**331 passed, 3 ignored**, artifact `17544909674`) and Windows run `51052916283` (**330 passed, 3 ignored**, application smoke PID 3792, artifact `17546146325`). Historical review inventories remain unchanged.

- [x] **Accept the manual native release gates** (2026-12-22) — maintainer accepted native Windows updater/hardware acceptance and macOS update-chain/Finder/Trash acceptance. Engineering evidence includes locked files, junctions, restricted parents, process-exit waiting and a real Windows application smoke launch. This is a maintainer acceptance, not a new independent test run.

- [x] **Complete the engineering distribution/licence inventory** (2026-12-22) — recorded exact Windows/macOS/AppImage evidence and 182-file/51-file CSV inventories. Found GPL-enabled playback, incomplete notices/source delivery, stale Mac packet coverage, open model/guide provenance and five Intel AppImage runtime files in FFmpeg's OpenCL dependency chain. **Result: HOLD; current AppImage no-publish; not legal clearance.** See [the review](docs/distribution-review-2026-12-22.md).

- [x] **Run engineering release-gate checks** (2026-12-22) — native Windows CI `51026938540` passed **329 tests** and release packaging; macOS CI `51026942481` passed **330 tests** and bundle verification. Local Linux passed **339 tests**, zero clippy warnings, 10 portable helper tests, manifest/migration checks, RustSec with zero vulnerabilities, two identical 36-file toolchain reviews, and current `.deb`/pacman/AppImage builds with checksum/extraction checks. These do not replace manual updater/hardware acceptance or qualified distribution review. No release tag.

- [x] **Apply dead-code decisions and unify format helpers** (2026-12-21) — removed directory index/recursive scan and alternate EXIF/thumbnail cache helpers; retained UI fields and renderer/media conveniences with targeted reasons. Unified STL/OBJ/3MF detection across MediaFile, thumbnails, badges and vault items, excluding unimplemented PLY, and used `is_gif`/`is_heic`/`is_3d` in folder processing and rendering. **Zero clippy warnings; 339 passed, 0 failed, 4 ignored.** Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Remove superseded dead-code entry points** (2026-12-21) — removed the old responsive `grid_metrics`, semantic-only `describe_encoded`, and legacy AI folder/byte/image helpers. Migrated their tests to `fixed_grid_metrics`, `describe_photo_encoded().semantic`, and `is_ai_generated`. Clippy reduced **21 → 16 binary / 16 → 15 test-target warnings**; **338 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Wire HEIF HDR/SDR badges into folder and vault grids** (2026-12-21) — added brand-filtered byte parsing, background folder/vault detection caches, and format-preference-aware badges below the type badge. Non-HEIF, unreadable, and unknown data shows no badge; vault plaintext stays in memory. Added parser/badge tests (**338 passed, 0 failed, 4 ignored**) and verified HDR, SDR, and non-HEIC rendering with the Mac GPUI driver; refreshed `02-sort.jpg`. Mac release build and strict codesign verification passed. No push.

- [x] **Structural lint cleanup** (2026-12-21) — moved production 3MF and `sips` helpers before their test modules with byte-identical content and grouped Gallery’s four overlay dimensions into `OverlayGeometry`, reducing its function from eight arguments to five. Clippy test-target warnings reduced **20 → 17**; only dead-code/unused-item warnings remain. Linux tests: **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Initializer and row-type cleanup** (2026-12-21) — converted four camera/filter initializers to struct-update syntax and named the downloader `TagSummaryRow` tuple without changing layout. Clippy test-target warnings reduced **26 → 20** (binary-only total 27); Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Second style/API cleanup batch** (2026-12-21) — cleaned 10 manual/API warnings covering derivable HDR defaults, STL prefix stripping, People borrowing/percentage division, and main sorting/search/boolean/panel simplifications. Clippy test-target warnings reduced **36 → 26**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **First style/API cleanup batch** (2026-12-21) — simplified 10 warnings across AI Browser, downloader CLI/retry logic and update helpers using `?`, direct `SharedString` borrowing, `while let`, `Option::filter`, `clamp` and function-pointer fallbacks. Clippy test-target warnings reduced **46 → 36**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Final original-condition cleanup batch** (2026-12-21) — cleaned the deferred flow image limit and nine main-UI guards covering map caches, vault metadata, selection bounds and hover pins. **All 68 original `collapsible_if` sites and all 16 flagged chunk sites are now clean.** Clippy test-target warnings reduced **56 → 46** (binary-only total 51); Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Downloader-flow condition cleanup** (2026-12-21) — cleaned the first 10 flow spans covering pagination, first-page errors, image/per-model limits, deep scan, prompt checks, URN/resources and base-model fallback. Missing/malformed resources still reach the base-model fallback. Clippy test-target warnings reduced **66 → 56**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Overlapping-condition block cleanup** (2026-12-21) — reviewed and cleaned eight spans in five whole blocks covering destination creation, image fallback, video frame handling, vault compaction and vault-face naming. Clippy test-target warnings reduced **74 → 66**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Fourth `collapsible_if` cleanup batch** (2026-12-21) — cleaned 10 face/Gallery guards covering ONNX/model lookup, folder filtering, lazy vault-face loading and face-edit matching, preserving lazy evaluation and borrow behavior. Clippy test-target warnings reduced **84 → 74**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Second `chunks_exact` cleanup batch** (2026-12-21) — converted the remaining eight embedding/map/render-test iterators, including the map-crossing loop whose remainder was confirmed unused. All 16 flagged chunk sites are now clean. Clippy test-target warnings reduced **92 → 84**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac beta release build and strict deep codesign verification passed (695 MB). No push.

- [x] **First `chunks_exact` cleanup batch** (2026-12-21) — converted eight direct pixel/float/triangle/hex loops to `as_chunks`/`as_chunks_mut`, preserving complete-chunk and remainder behavior; video render size/pointer math was untouched. Clippy test-target warnings reduced **100 → 92**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac beta release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Third `collapsible_if` cleanup batch** (2026-12-21) — cleaned 10 downloader/gallery sites covering limits, version deduplication, directory creation, log locking, sidecar paths/metadata and face-drag start. Clippy test-target warnings reduced **110 → 100**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **Second `collapsible_if` cleanup batch** (2026-12-21) — cleaned 10 more independent sites in downloader CLI/utilities, media geo/metadata/scanning and update recovery, preserving evaluation order and fallback behavior. Clippy test-target warnings reduced **120 → 110**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **First `collapsible_if` cleanup batch** (2026-12-21) — cleaned 10 straightforward sites in build metadata, Activity, AI Browser path expansion, HDR parsing and tag-model lookup, preserving first-match/control-flow behavior with let-chains. Clippy test-target warnings reduced **129 → 120**; Linux tests remain **336 passed, 0 failed, 4 ignored**. Mac release build and strict deep codesign verification passed (695 MB). No push.

- [x] **First low-risk clippy cleanup batch** (2026-12-21) — fixed unused imports/mutability, replaced deprecated `on_scroll_wheel`, simplified test slices and map assertions, and used `repeat_n`; preserved macOS-only imports/layout behavior with `cfg` and shadowing. Clippy test-target warnings reduced **142 → 129**; `cargo test --locked --offline`: **336 passed, 0 failed, 4 ignored**. Mac `build-app.sh release` and strict deep codesign verification passed (695 MB bundle). No push.

- [x] **Skip AUR and complete the first review cleanup** (2026-12-21) — removed the AUR release gate and marked its historical files unsupported; removed unused direct `arboard`/`notify` dependencies and regenerated `Cargo.lock`; reconciled the stale updater migration text. `cargo test --locked --offline`: **336 passed, 0 failed, 4 ignored**. Clippy exits successfully with no unused-dependency warnings; remaining style/dead-code warnings are tracked separately. No tag or push.

- [x] **Linux `.deb`, pacman and AppImage packaging** (2026-12-20; AUR skipped in the 2026-12-21 review follow-up) — added reusable packaging scripts and static desktop/AppStream/AppRun files; Linux release job builds `.deb` and full AppImage (pinned linuxdeploy/appimagetool, bundled libmpv/FFmpeg + models/ORT, extract-and-verify no FUSE), and the Arch container job builds `.pkg.tar.zst`. AppImage detects `$APPIMAGE` and disables self-install in favour of the release page. Locally built/validated all three formats from a release-layout tarball. No release tag yet for these additions; AUR is retained only as unsupported historical reference and is not checked by CI.

- [x] **Release v0.5.3** (2026-12-20) — version bumped in `Cargo.toml`/`Cargo.lock`; committed working-tree updates (background vault import/Local tasks, vault writer exclusion and compaction resilience, safe media/sidecar publication and numbered CSV reports, update staging/recovery/v2 routes, dependency upgrades and notices, refreshed 26-image User Guide) and pushed/tagged `v0.5.3` (`9e5fce2`). Full suite 336 passed, 0 failed, 4 ignored on Linux; local Mac release rebuilt as 0.5.3; release workflow run 50667924301 succeeded and published all six full/core archives, checksums, signed v2 `latest.json` + `.sig` with the one-time 0.5.0–0.5.2 migration notes at https://github.com/rowlandwatkins/assetvault/releases/tag/v0.5.3.

- [x] **Refresh user guide and screenshots for working-tree features** (2026-12-20) — updated `docs/user-guide.md` and the in-app 24-section User Guide for the current UI and features: fixed five-column Image Browser/AI Browser grids with smooth source/properties/rail animations, 51-pt Mac title bar and toggle placement, background vault import and Activity Local tasks, tag/User viewers, hash/CSV/sidecar download details, update recovery and 0.5.0–0.5.2 migration, licensing/notices and limitations. Captured and converted 26 `assets/guide/*.jpg` screenshots (900×600) on macOS with the GPUI driver using synthetic sample data; added 22–26 for image/video tags, Tag Viewer, User Viewer, Local tasks and Updates.

- [x] **Release v0.5.2** (2026-12-19) — version bumped in `Cargo.toml`/`Cargo.lock`; progress/update docs refreshed for the post-v0.5.1 work (fixed five-column AI Browser Models/Images/Videos grids, image/video tags via Civitai tRPC with caching/fallback, clickable tag chips + Tag Viewer, clickable Creator + User Viewer, smooth sources-panel hide/show grid resize). Full suite 267 passed, 0 failed, 3 ignored; local Mac release rebuilt as 0.5.2; tag `v0.5.2` release workflow run 50609497769 succeeded and published macOS/Windows/Linux core+full archives, checksums, `latest.json` + `.sig` at https://github.com/rowlandwatkins/assetvault/releases/tag/v0.5.2.

- [x] **Fix source panel hide/show grid resize/repaint** (2026-12-19) — the left source panel used a keyed one-shot width effect while the five-column grid immediately used the target width, so toggling sources jumped/repainted the grid. Replaced with a stable `sources-panel-progress` value transition (180 ms ease-in-out, reversible/reduced-motion aware) shared with the grid layout width (`layout.source_width * (target - progress)`), matching the right properties pane; panel wrapper width animates, divider border moved to the animated wrapper edge (hidden at width 0), and resize handle only appears when fully open. 267 tests green; local Mac rebuild.

- [x] **AI Browser Creator link and User Viewer** (2026-12-19) — generalized `tag_view`/`TagReturn` into `FeedView::{Tag(MediaTag), User(String)}` + `FeedReturn`; `open_tag_viewer`/`open_user_viewer` share `open_feed_view` (save original browse/query/type/sort once, switch to Images/Newest/default filters), `close_feed_view` restores and reloads. Inspector **Creator** row is now a blue clickable link for model/image/video results and copies normally via Copy all metadata. `Discovery` uses `username=<creator>` with Images tab for User feeds (no tag_ids); Tag feeds unchanged (`tags=<id>`). Viewer bar title/Back/Refresh and empty/loading wording adapt to tag vs user. Chaining preserves original Back. Docs/progress updated; 267 tests green; local Mac rebuild.

- [x] **AI Browser tag hyperlinks and Tag Viewer** (2026-12-19) — `MediaTag {id, name}` now carried by `fetch_image_tags`/`MediaTags::Ready`; inspector Tags row renders clickable chips. Clicking calls `open_tag_viewer` (saves previous browse/query/type/sort, switches to Images with query/default filters cleared and `Discovery.tag_ids = [id]`, which appends numeric public API `tags=<id>`); tag viewer bar shows Back, `Images tagged “name”`, and Refresh. Clicking another tag replaces active tag while preserving original Back; `close_tag_viewer` restores prior state and reloads. Empty/loading wording adapts to tag context. Verified live public API `tags=531` filter by probe; added URL-scoping test; docs/progress updated. 267 tests green; local Mac rebuild.

- [x] **AI Browser image/video tags via Civitai tRPC** (2026-12-19) — investigated `civitai.red/images/152185346`: public `/api/v1/images` has no tags; the page calls `tag.getVotableTags` with `{id, type:"image"}` (lowercase). Added isolated `ai_search::fetch_image_tags` using `/api/trpc/tag.getVotableTags` with Referer/Origin/x-trpc-source headers, 1 MiB limit, rating filter via tag `nsfwLevel`, and unit-tested parser/dedupe. Selecting an image/video result lazily fetches tags with `MediaTags::{Loading,Ready,Failed}`, cached in memory per `site:id:ratings` (max 512), shown in the inspector Tags row (`Loading…`/`Unavailable` fallback) and included in Copy all metadata; failures are non-fatal. Docs/progress/session updated; 266 tests green; local Mac rebuild.

- [x] **Fix AI Browser Models/Images/Videos to five per row** (2026-12-19) — render_workspace now always uses `fixed_grid_metrics(5, GAP)` for both Image Browser and AI Browser browse tabs (model cards keep their 4:3 + 76 px height, image/video cards cell+label height); card width scales smoothly with available width. `grid_zoom_controls` hides the thumbnail/model-size slider for AI Browser browse grids (kept for offline Model Library) and removes the unused `preferred` sizing path. Docs/progress updated; 265 tests green; local Mac rebuild.

- [x] **Release v0.5.1** (2026-12-19) — version bumped in `Cargo.toml`/`Cargo.lock`; progress/update docs refreshed for the post-v0.5.0 work (update toasts, five-column smooth grid, animated left rail/right properties/Activity panes, 51-pt Mac title bar with 1.5× toggles and double-click guards, moved appearance/properties toggles, HEIC face-correction fix, face move/resize/rename/reassign). Full suite 265 passed, 0 failed, 3 ignored; local Mac release rebuilt as 0.5.1; tag `v0.5.1` release workflow run 50569757306 succeeded and published macOS/Windows/Linux core+full archives, checksums, `latest.json` + `.sig` at https://github.com/rowlandwatkins/assetvault/releases/tag/v0.5.1.

- [x] **Animate left activity rail collapse/expand** (2026-12-19) — `rail_progress` (`activity-rail-progress`, 180 ms ease-in-out, reversible/reduced-motion aware) drives shell rail wrapper width and sliding contents; right border divider slides smoothly left under the Mac traffic lights; `app_title_bar` tracks animated rail width so title-bar controls stay fixed at their window positions; `render_workspace` uses `PanelPreferences::layout_with_rail` with the animated rail width so the five-column grid scales continuously too. 265 tests green; local Mac rebuild.

- [x] **Remove “5 per row” status-bar text** (2026-12-19) — Image Browser’s `grid_zoom_controls` now returns an empty element instead of the “5 per row” label; grid remains fixed at five columns. Docs/TASKS updated. 265 tests green; local Mac rebuild.

- [x] **Replace Activity drawer “Hide” text with close icon** (2026-12-19) — header action now `Button::new("hide-activity").xsmall().ghost().icon(Icon::new(IconName::Close)).tooltip("Hide Activity").accessibility_label("Hide Activity")`. 265 tests green; local Mac rebuild.

- [x] **Animate Activity pane open/collapse** (2026-12-19) — `activity_panel` now always participates in a stable height transition (`activity-panel-progress`, 180 ms ease-in-out, reversible, reduced-motion aware) instead of mounting/unmounting abruptly; wrapper height animates from 0 to the preferred/constrained panel height while the fixed-height inner header/list/resize handle are clipped; the main content flex area grows/shrinks smoothly above the status bar. Applies in Image Browser, AI downloads and Model Library views. 265 tests green; local Mac rebuild.

- [x] **Animate right properties pane open/collapse** (2026-12-19) — replaced the one-shot width animation with a stable value transition (`meta-panel-progress`, 180 ms ease-in-out, reversible mid-flight, respects reduced motion); right pane width and the five-column grid width are derived from the same interpolated progress, so the pane slides smoothly while thumbnails resize continuously and the divider handle follows the animated edge. 265 tests green; local Mac rebuild.

- [x] **Prevent title-bar toggles from triggering window zoom** (2026-12-19) — wrapped the macOS title-bar activity and properties toggles in stateful guard `div`s whose `on_click` calls `cx.stop_propagation()`, so double-clicking either button no longer reaches `TitleBar::on_double_click` (`window.titlebar_double_click()`). Double-clicking the title text/background still zooms normally. 265 tests green; local Mac build.

- [x] **Enlarge macOS title bar and icon toggles by 1.5×** (2026-12-19) — `TITLE_HEIGHT` 34 → 51 (traffic lights re-centred automatically); title-bar activity toggle and properties toggle use 36 px buttons with 27 px icons (1.5× the 24 px small icon-button standard), 9 px radius; toolbar/rail toggles elsewhere unchanged. 265 tests green; local Mac rebuild.

- [x] **Move properties pane toggle to top bar far right** (2026-12-19) — shared `PhotosApp::metadata_toggle`; on macOS the icon now sits at the far right of the custom title bar (where the appearance toggle used to be), while non-macOS keeps it at the far right of the top toolbar; hidden in AI Browser. 265 tests green; local Mac rebuild.

- [x] **Top-right properties pane collapse icon** (2026-12-19) — Image Browser toolbar now ends with a ghost icon button using `PanelRightClose` (hide) / `PanelRightOpen` (show), wired to `toggle_inspector` with tooltip/⌥⌘I hint; hidden in AI Browser (no property pane). Existing divider toggle retained. 265 tests green; local Mac rebuild.

- [x] **Move light/dark appearance toggle under User Guide in activity rail** (2026-12-19) — removed from Mac title bar / non-Mac top toolbar; now a 36px rail button below User Guide with tooltip/action hint, matching other rail buttons. All platforms use bottom-left rail placement; docs/guide/menu description updated. 265 tests green; local Mac rebuild.

- [x] **Five-column Image Browser grid with smooth resizing** (2026-12-19) — folder/vault Image Browser now fixes 5 columns and computes card width continuously from available grid width (`Layout::fixed_grid_metrics`), so enlarging the window or collapsing the inspector smoothly scales thumbnails/captions instead of adding columns; the unused thumbnail-size slider is omitted for Image Browser instead of showing a status/Settings label (AI Browser result grids keep their slider; the "5 per row" label was later removed). Added panels assertions; 265 tests green.

- [x] **Fix face correction decode/coordinate handling for HEIC/preview images** (2026-12-19) — face scans/vault scans now decode previews at PREVIEW_MAX (2560) matching the Gallery preview coordinate space; folder correction falls back to cached/generated preview when direct decode fails, vault correction falls back to encrypted thumbnail; corrected bbox is scaled between viewer coordinates and decoded image dimensions before recognition/embedding, then stored in viewer coordinates. Broader ftyp brand hint (all non-AVIF ftyp → heic), clearer decode error. 265 tests green; local Mac rebuild.

- [x] **Scrollable dropdown lists for rename/merge and face reassignment** (2026-12-19) — rename/merge modal's person list and face "Move to another person" picker now use full-width vertical rows in a bounded scrollable list instead of wrapping buttons. 265 tests green; local Mac rebuild.

- [x] **Rename/reassign person from a gallery face box** (2026-12-19) — right-click a face box for native context menu: **Rename person…** reuses the People rename/merge dialog; **Move face to another person…** opens a native picker listing current folder/vault people plus "Move to new unnamed person", moving only that face and rewriting folder SQLite or encrypted vault bundles, updating overlays/cover and showing a success toast. Added `person_id` to NamedFace, `FaceIndex::move_face_to_person`, `VaultFaceIndex::move_face_to_person`, unit tests; verified with Linux GPUI driver (rename saved; move to new person split cluster). 265 tests green.

- [x] **Move/resize face boxes to correct face positions** (2026-12-19) — click a face box in the Gallery to enter edit mode; drag the box to move, drag corner handles to resize, Confirm or Cancel/Esc. Confirm re-runs YuNet/SFace (with five-point landmark fallback if detector misses), replaces the face in folder SQLite or encrypted vault bundles, re-clusters (carrying old name when the cluster had one face), updates cover/overlays and shows a success toast. Added `FaceIndex::replace_face`, `VaultFaceIndex::replace_face`, `faces::recognize_corrected_face`, tests; verified with Linux GPUI driver (bbox moved from 207.8,182.5 to 242.5,209.4 and persisted). 263 tests green.

- [x] **People scan includes HEIC/HEIF/AVIF/GIF** (2026-12-19) — fixed People/vault face scan extension filter (was jpg/jpeg/png/webp/bmp/tif/tiff), which excluded iPhone HEIC photos and explained 221 vs 1463 in Pictures; enabled image crate gif feature; remaining difference is 3D files. Docs updated; 261 tests green.

- [x] **Update notifications** (2026-12-19; released in next tag after v0.5.0) — native GPUI toast notifications (same style as copied text): info on update available, success on update ready/restart, success on up-to-date check, error on check/download failure, and a one-time `Updated to AssetVault X.Y.Z` success toast after the update helper relaunches the app (marker file in config, consumed on startup). Docs updated; 261 tests green.

- [x] **In-app update mechanism** (2026-12-19) — Settings → Updates and AssetVault → Check for Updates… check a signed GitHub Release `latest.json` (Ed25519 signature verified with embedded public key), compare versions, download a core archive (preserving existing tag ONNX models when hashes match) or full archive, verify SHA-256, stage/extract, verify codesign on macOS, and install via detached restart helper (sh on macOS/Linux, PowerShell on Windows). Release workflow packages core+full archives, generates/signs manifest using `ASSETVAULT_UPDATE_SIGNING_KEY` secret, and uploads it; private dev key kept outside repo at `~/.config/assetvault/update-signing-key.pem`; docs/updates.md added. Unit tests for version compare and signature rejection; 261 tests green.

- [x] **Added date/time in file properties** (2026-12-19) — Inspector File → Dates now lists **Added** before Created/Modified. Vault items use the existing `.pvlib` `added_at` import timestamp; folder files use a persistent first-seen time recorded during folder scanning in the local cache (`<hash>.added.json`). Added time is preserved across relaunches; metadata files remain unencrypted local cache only. Test added for Dates row; suite 259 green.

- [x] **ML section in Activity** (2026-12-19) — `MlJob`/`MlKind`/`MlState` list inside Activity: face scans (folder/vault) update progress per chunk and finish completed/failed/cancelled; tag computations add running `Tags · file` jobs, finish ready/unavailable/failed, and cancel when selection/vault clears. Activity header shows ML running count; Clear history removes finished ML jobs; Dock tile badge remains transfer-only. Unit tests for ML job lifecycle.

- [x] **Face overlay toggle and hover names** (2026-12-19) — gallery face boxes can be toggled with **B**, the eye button in the gallery bar, or Settings → Image Browser → Show face boxes in the gallery; preference persists in `display.json`. Name labels are hidden until hovering over their face box (with softened border highlight). Verified toggle via GPUI driver.

- [x] **HEIC/HEIF/AVIF tagging and face scans** (2026-12-19) — `media::thumb::decode_bytes_for_analysis` detects `ftyp` brands and falls back to macOS ImageIO/`sips` (private temp, deleted immediately) when the `image` crate cannot decode; applied to semantic/Danbooru tagging, folder and vault face scans, and folder face cover crops. Tag sessions stay on CPU to avoid a Core ML MLProgram SIGABRT on WD14. Verified on M1 Max with a HEIC converted from `lena.jpg`: SigLIP and Danbooru tags returned, face scan indexed HEIC; 257 tests pass locally.

- [x] **Danbooru tag backend (WD ViT Tagger v3)** (2026-12-19) — added Apache-2.0 WD14 ONNX tagger (`assets/tags/wd-vit-tagger-v3.onnx` fetched, `danbooru_tags.csv` committed) in `src/tags/danbooru.rs`: white-padded square 448×448 BGR preprocessing, 10,861-tag scored output, rating argmax + general >0.35 + character >0.85, shown in the Tags tab under **Danbooru tags** alongside SigLIP 2; useful for Civitai JPGs without EXIF. Verified on lena (1girl/long hair/hat/etc., rating sensitive). Model fetch/bundling updated for macOS/Windows/Linux.

- [x] **Semantic tagging (SigLIP 2)** (2026-12-19) — original AssetVault tag detection: `src/tags/` loads `labels.bin` (VLBL) and runs `vision_model_fp16.onnx` via shared ONNX Runtime (native EP with CPU fallback), exposed as the inspector **Tags** tab with top-5 “Search model tags” and scores for folder photos and unlocked vault items (memory-only cache, cleared on lock/close). Added `assets/tags/{labels.txt,labels.bin,README.md}`, `scripts/fetch-tag-models.sh`, `scripts/make-tag-labels.py`; release/CI workflows bundle the model; local verification on `lena.jpg` returned reflection/portrait/person scores. 256 tests green.

- [x] **Face recognition phase 3a — native CoreML/DirectML/OpenVINO backend selection** (2026-12-19) — `ort` native EP features + `ASSETVAULT_FACE_BACKEND` (`auto`/`cpu`/`gpu`/`ane`); macOS Auto uses CoreML MLProgram for YuNet (SFace CPU), `gpu`/`ane` both through CoreML with Core ML cache directory, automatic CPU fallback if native session init fails; Windows/Linux auto-detect DirectML/OpenVINO when runtime supports them. Full suite 247 passed locally.

- [x] **Face recognition — right-click remove false captures** (2026-12-19) — native context menu on People cards: Remove this face capture (cover face; person disappears if empty), and Remove all N faces in this person for multi-face clusters; works for folder SQLite and encrypted vault bundles (rewrites affected bundles), original photos untouched. Verified with GPUI driver (3→2→cluster removed); 3 new unit tests (250 total).

- [x] **Face recognition — inline name editing** (2026-12-19) — click a person card's name row (including "Unnamed person") to edit inline with Save/Cancel/Enter/Esc, pencil icon and hint; folder SQLite and encrypted vault bundle rename paths. Verified with GPUI driver (renamed first cluster to Bob).

- [x] **Face recognition — drag-and-drop person merging** (2026-12-19) — drag a native person card onto another card to merge clusters (folder SQLite and encrypted vault bundles); native drag preview, drop-target highlight and hint; target keeps its name or adopts the dragged name if unnamed. Verified with GPUI driver (7→6 clusters, combined faces); tests added for name carry-over.

- [x] **Face recognition phase 2b — encrypted vault faces** (2026-12-19) — encrypted face bundles inside existing `.pvlib` embeddings (boxes, embeddings, cluster ids, labels, 96×96 crops) with unlock-only background scan, vault People cards/filter, encrypted rename/merge persistence, and vault viewer overlays; no plaintext vault-face data. Unit tests cover bundle round-trip, persistence/compaction/lock checks, clustering/rename/merge and vault filter (247 tests total). Verified on M1 Max app with demo vault scan/reload.

- [x] **Face recognition phase 2a — folder People workspace** (2026-12-19) — local SQLite face index with incremental clustering/rename/merge (`src/faces/index.rs`), background chunk scanner (`src/faces/scan.rs`), native GPUI People workspace with face cards/crops, scan progress, person filter chip, rename/merge modal (`src/people.rs`), native viewer face-box/name overlays (`src/gallery.rs`), Settings shortcut, pinned model/runtime fetch scripts and release bundling (macOS `.app` resources/Frameworks, Windows zip, Linux tarball), CI fetch steps. 242 tests green locally; GPUI driver scan/rename/filter flow verified.

- [x] **Face recognition phase 1 — CPU engine foundation** (2026-12-19) — `src/faces/` YuNet 5-landmark detector + 5-point ArcFace alignment + SFace 128-d embeddings via ONNX Runtime (`ort` dynamic loading, CPU EP, no wgpu); pinned model fetch script (`scripts/fetch-face-models.sh`, YuNet MIT + SFace Apache-2.0 int8) and `assets/faces/README.md`; 12 new unit/smoke tests (238 total Linux). UI/index/vault wiring and native EPs are next phases.

- [x] **Windows x86-64 support and release packaging** (2026-12-19) — cross-platform `src/fsutil.rs` replaces Unix-only rustix/metadata paths (Windows file IDs via `GetFileInformationByHandle`, no-replace `MoveFileExW`, disk-space API, no-follow checks); added Windows CI (`.github/workflows/windows.yml`) and Windows release job using the GNU-host Rust `beta-x86_64-pc-windows-gnu` toolchain + MinGW + shinchiro `mpv-dev`, packaging `assetvault.exe` with bundled `libmpv-2.dll` into `AssetVault-<version>-windows-x86_64.zip`. Windows CI green (226 passed, 0 failed, 3 ignored) and **v0.4.0** released with macOS, Windows and Linux assets.

- [x] **Native libmpv video playback + bundled macOS dylibs** (2026-12-18) — Videos tab opens a native libmpv software-rendering player with play/pause, seek, ±5 s, mute, audio and keyboard controls; `build-app.sh` bundles libmpv and Homebrew dependencies into `AssetVault.app/Contents/Frameworks` with `dylibbundler`, deduplicates rpaths and verifies no `/opt/homebrew` references. CI/release workflows install `mpv dylibbundler` and verify the bundle; released as **0.3.0**.

- [x] **CI and release automation** (2026-12-18) — CI now runs green on `macos-15` with `actions/checkout@v7` (SHA-256 repository support) and `upload-artifact@v7`; added tag-triggered `.github/workflows/release.yml`, bumped version to **0.2.0** (now **0.2.1** with the Linux x86-64 release job), and made `build-app.sh` derive its bundle version from `Cargo.toml`. Releases publish macOS arm64 zip and Linux x86-64 tar.gz plus SHA-256 checksums. See [docs/ci.md](docs/ci.md).

- [x] Implement [Stages 6–8](docs/ai-browser-design.md): portable model records, optional embedded previews, local verification, offline Library and coordinated folder archives. Native review and live transfer checks remain above.

- [x] Integrate the Civitai folder downloader as `src/civitai_download/` (no external checkout or path dependency) and refresh all documentation. Recaptured every `assets/guide/*.jpg` screenshot with the GPUI driver on macOS and added five AI Browser sections (discovery, filters/sorting, details/gallery, settings, downloads/Activity) to the in-app User Guide and `docs/user-guide.md`. Linux `cargo test`: 203 passed, 0 failed, 3 ignored.

- [x] Implement [AI Browser](docs/ai-browser-design.md) discovery, per-tab filters, gallery, metadata copying, settings and Activity with verified-file download support. Live transfer checks and Mac UI review remain above.

- [x] **User Guide screenshots refreshed for the current UI** (2026-12-16) —
      all `assets/guide/*.jpg` recaptured against the 20-file Examples folder
      and a demo vault with the latest app (activity bar, title bar, folder/
      vault overviews, gallery with filmstrip/inspector, display options,
      dark mode, About); 13-user-guide.jpg shows the updated in-app guide.
      The camera-EXIF sample now identifies as AssetVault.

- [x] **Renamed product to AssetVault** (2026-12-16) — app/window/menu/About/
      User Guide name `AssetVault`; Cargo package and binary `assetvault`;
      bundle `target/AssetVault.app` (app ID since changed to
      `me.rowlandwatkins.prismvault.direct`); config/
      cache directories moved to `assetvault` (one-time migration from the
      legacy `AssetVault` directory preserves the vault list,
      display prefs and caches); `ASSETVAULT_BUILD_HASH`; sips temp prefix
      `assetvault-`; CI workflow, README/design/guides updated. About + guide
      screenshots refreshed.

- [x] [Unlocked vault search and sorting](docs/search-and-indexing.md) with session-local queries, stable selection and filtered gallery navigation. No vault format changes.
- [x] Resizable gallery filmstrip and inspector, animated panel toggles, Fit/1:1 controls and shared File details. Both resize handles confirmed on Mac.

- [x] Shared folder and vault gallery with bounded filmstrip, optional inspector and immersive view (`3cd79ce`). Reviewed all three Mac folder layouts.

- [x] Folder and vault overviews, sliding File/EXIF tabs, centred thumbnail grid,
      EXIF orientation handling and global macOS appearance toggle.

- [x] Dedicated Mac title bar, independent activity toggle and resizable panels with saved layout (`4c8aa4f`).

- [x] [Workspace shell](docs/workspace-architecture.md): vertical activity bar, Image Browser, Settings and Help.

- [x] Image Browser settings, optional search row and saved display preferences (`60e30f9`).

- [x] Status-bar-only progress with a 400 ms delay (`b349b87`).

- [x] First visual pass: quieter folder and vault grids, format badge toggle,
      source title, sidebar polish and AI indicator states. [Verification](docs/progress.md).

- [x] **Grid fills full screen + card-size zoom control** (2026-12-16) —
      removed the 12-column cap (responsive columns up to 64 from available
      width) so full screen / wide windows use the space; added a `−` / `+`
      pill at the bottom-right of the grid (folder and vault grids) that steps
      card size through 88–240 px (rows/columns reflow automatically; tooltips
      "Smaller cards"/"Larger cards").

- [x] **GUI design review pass** (2026-12-16) — implemented all review
      recommendations: WCAG-contrast badge palette (white text ≥ 4.5:1);
      embedded SVG icons for padlock (closed = locked, open = unlocked) and
      map pin; constant 2px card borders with distinct hover (tinted blue) vs
      selected (blue + bold name) states; overlay hint text legible on dark;
      removed clipped carousel arrows; responsive grid columns (2–12) derived
      from available width; EXIF tab grouped into sections with humanised
      labels; Location/Altitude split rows; metadata panel widened to 300px;
      mini-map fills available height with scale bar, north indicator and
      attribution + "click map to enlarge"; dark mode (toolbar moon/sun toggle,
      View → Appearance Light/Dark, dark map palette, dark-aware scale/N
      pills); image viewer zoom (scroll, +/−, 0 reset) & drag pan for folder
      and vault viewers; sort button restyled as outline control with icon &
      caret + grid header border/status; no-results & empty-folder states with
      Clear search; placeholder icons for loading thumbs; hover full-name pill
      and row × buttons on hover; sidebar active accent bar & empty hint;
      restyled metadata-panel divider handle; Enter submits vault password;
      ⌘F focuses search; arrow keys move grid selection, Enter/Space opens;
      User Guide redesigned with section table of contents + Prev/Next +
      Appearance section; regenerated all guide screenshots from Examples;
      `06-camera-exif.jpg` regenerated with proper rational EXIF.

- [x] **Examples folder + refreshed User Guide screenshots** (2026-12-16) —
      20 synthetic sample files covering JPG (geotagged EXIF + XMP, AI-marked,
      camera EXIF, panorama, grayscale), PNG (RGBA + text chunk), animated GIF,
      WebP, HEIC, AVIF, BMP, TIFF and 3D (STL torus, OBJ cube, 3MF pyramid)
      created in `~/Documents/Examples`; all User Guide screenshots retaken
      against that folder (no personal photos). Also fixed an OBJ loader crash
      exposed by the cube sample (quad triangulation + per-vertex normals;
      `e3e4634`).

- [x] **User Guide with screenshots** (2026-12-16) — in-app **Help → User Guide**
      (⌘?): scrollable overlay with 12 sections (overview, badges/
      sorting, search, viewer, 3D, EXIF, location/maps, new vault/folder,
      vaults lock/unlock, vault grid, vault viewer, menus/About) and embedded
      screenshots in `assets/guide/*.jpg`; plus a markdown version at
      `docs/user-guide.md`. Screenshots captured with the driver on the Mac.

- [x] **Native macOS menu bar + About dialog** (2026-12-16) — full menu bar
      (AssetVault: About, Services, Hide/Hide Others/Show All via NSApplication,
      Quit; File: Open/New Vault/New Folder; Edit: Undo/Redo/Cut/Copy/Paste/
      Delete/Select All; View: Toggle Sidebar ⌥⌘S, Toggle Metadata ⌥⌘I;
      Window: Minimize ⌘M, Zoom; Help: About). About dialog shows the app icon
      (assets/icon-256.png rendered from the SVG), AssetVault, Version 0.1.0,
      Build `<short git hash>` (build.rs → env/git/.build-hash) and
      "by Rowland Watkins". Root view now tracks focus so menu/key actions
      dispatch. Fixed GPUI RenderImage BGRA order (map/3D/vault images/icon
      colours were R/B swapped).

- [x] **New AssetVault app icon** (2026-12-16) — designed `assets/icon.svg` (a
      steel vault door with bolts/spokes/combination dial holding a framed
      photo — "your photos in a vault"); the legacy icon is kept at
      `assets/AppIcon-legacy.icns`. Rendered the SVG to an iconset and packed
      `resources/AppIcon.icns` (16–1024px, all @1x/@2x slots) for the `.app`
      bundle.

- [x] **Location improvements** (2026-12-16) — clicking the mini-map opens an
      enlarged map overlay (drag pan, scroll zoom 0.25°–120°, arrows pan, Esc/
      backdrop close, coords + span + Open in Maps); hovering a grid card
      expands the pin badge with 3-decimal coordinates; long EXIF values
      truncated in the table (full value still copied on double-click); XMP GPS
      fallback (`exif:GPSLatitude="51,30.0N"` attribute or element) for files
      without an EXIF block.
- [x] **GPS location detection + offline mini-map** (2026-12-16) —
      `media/geo.rs` extracts EXIF GPS across JPEG/TIFF/PNG/WebP/HEIC;
      folder pipeline caches in `*.geo.json`, vault items derive in memory from
      decrypted blobs; pin badge bottom-left on thumbnails; `Location` row in
      File tab; offline vector mini-map (`media/map.rs`, Natural Earth 1:110m
      land in `media/land.txt`) in the bottom half of the metadata pane with
      coordinates and *Open in Maps*.
- [x] **Metadata panel empty until an image is selected** (2026-12-16) — folder
      panel no longer falls back to the first file; switching/opening a folder
      or unlocking a vault clears selection; viewer selection/stepping updates
      the panel.
- [x] **Folder viewer prev/next footer** (2026-12-16) — full-screen folder
      viewer gained the vault viewer's footer: ‹ / `name · n of m` / › / Close
      (Esc), wrap-around stepping in sync with metadata/preview/3D.
- [x] **Native panel settle delay before modals** (2026-12-16) — 250 ms
      background wait after Open/New-Vault native dialogs return before showing
      the password modal, so the native panel can't linger on screen.
- [x] **Vault/folder switching + vault image viewer** (2026-12-16) — clicking a
      folder clears vault mode; sidebar headers use `muted_foreground`;
      double-click a non-3D vault item opens full-screen viewer (decrypt+decode
      off-thread, `sips` fallback via private temp dir for HEIC/AVIF), ←/→ wrap,
      ‹/› buttons, Esc/backdrop close; missing vault files dropped on load.
- [x] **Vaults: unlock existing `.pvlib` + persistent vault list** (2026-12-16) —
      Open (⌘O) accepts folders and `.pvlib`; vault paths persist in
      a per-user config file (`vaults.json`, paths only); locked vaults appear
      muted in the left pane and unlock on click; password modal
      is mode-aware (Create/Unlock) and autofocuses the field.
- [x] **Vault item metadata: AI / EXIF / 3D** (2026-12-16) — selection drives the
      right panel (File: name/kind/size/modified/AI/vault; EXIF parsed from the
      decrypted blob, in-memory cache); AI badge via background blob-decrypt
      scan; double-click STL/OBJ/3MF opens the interactive 3D viewer.
- [x] **Drag & drop into a vault** (2026-12-15) — vault grid is a drop target
      (blue border while hovering); shared `add_paths_to_vault` path.
- [x] **Vault thumbnails stay encrypted** (2026-12-15) — audit confirmed vault
      items never touch plaintext disk caches; thumbs live inside `.pvlib`, only
      decrypted to memory; `sips` uses a private 0700 temp dir removed at once.
- [x] **Encrypted vault (`.pvlib`) — Phase 1** (2026-12-15) — ported the iced
      vault library (`src/vault/`, Argon2id + XChaCha20-Poly1305, record log,
      catalogue, compaction; ~126 tests); + New > New Vault… (⌘N) with password
      modal; lock icon in sidebar; vault grid decrypts thumbnails; Add Photos…
      encrypts files + thumbnails; status bar shows vault item count.
- [x] **Grid header row: centred search + sort** (2026-12-15) — search + sort
      live in a thin header row inside the grid column (centred over the grid).
- [x] **Toolbar** (2026-12-15) — gpui-kit `Toolbar`: **Open** (FolderOpen, ⌘O),
      **+ New** dropdown (New Vault… ⌘N / New Folder… ⇧⌘N).
- [x] **Status bar** (2026-12-15) — gpui-kit `StatusBar`: sidebar toggle, item
      count, metadata toggle, background progress bar + N/M.
- [x] **Interactive 3D viewer** (2026-12-15) — drag rotate, shift/right-drag
      pan, scroll zoom; 800px in-memory `RenderImage`; 3MF support; 3D
      thumbnails/previews via the software renderer.
- [x] **HEIC/AVIF support** (2026-12-15) — `sips` fallback for thumbnails and
      viewer previews; grid images never run AI detection inside render.
- [x] **Background processing pipeline + progress bar** (2026-12-15) — 4 workers
      × 8 files: AI flag + 256px thumb (+ now GPS location), disk-cached; bottom
      bar progress bar.
- [x] **AI-generated badge** (2026-12-15) — filename + head/tail metadata scan
      (UTF-8/UTF-16LE markers) → pink AI pill.
- [x] **Folder viewer + carousel** (2026-12-15) — overlay, looping carousel,
      arrow keys, Esc/backdrop close, no settle bounce.
- [x] **Right metadata panel** (2026-12-15) — File/EXIF tabs, two-column table,
      copy on double-click + toast, Created/Modified, lazy EXIF cache.
- [x] **Search + sort dropdown** (2026-12-15) — filename filter and
      Date/Name/Size/File type + Reverse.
- [x] **Animated sidebar + collapse toggle, metadata panel toggle, 6 columns,
      card polish (type badge, filename, hover/selection borders)** (2026-12-15).
- [x] **Virtualized grid, async folder scan, folder list, native folder picker,
      empty state, `.app` bundle** (2026-12-15).

## Test Suite

- `cargo test --locked` — **378 passed on Linux, 0 failed, 4 ignored**. Includes vault, media, gallery, AI discovery, independent filters, queue, responsive-panel, and face-assignment tests. Windows GNU compile, Mac debug build/strict codesign, real reqwest HTTPS, and GPUI smoke also passed locally. See [progress](docs/progress.md) for manual verification and limitations.
- Manual verification via the GPUI driver (debug builds):

```shell
GPUI_KIT_DRIVER=stdin cargo run
# commands: screenshot <path>, click x y | click label:"…", move x y,
#           drag x y to x y steps=N, scroll x y dx dy line, key <combo>,
#           type <text>, find label:…, resize, wait, quit
```

The driver keeps the app from activating on macOS (never steals focus); set
`GPUI_KIT_DRIVER_FOREGROUND=1` for real activation, or use
`GPUI_KIT_DRIVER=socket:<path>`. Native file dialogs cannot be driven by the
driver — vault create/unlock flows were tested with a temporary env-driven source
bypass on the Mac copy (reverted before committing).

Or run the app bundle:

```shell
bash build-app.sh release   # then open the .app in target/
```

## Known Limitations

- The folder watcher covers the open folder only, not subfolders or open Insights; changes made by another computer on a network drive may be missed.
- Semantic embeddings (`media/embedding.rs`) are not exposed in the UI; HEIF
  HDR/SDR badges are implemented, but semantic search remains unwired.
- Mini-map uses 1:110m Natural Earth coastlines/countries only (no roads/labels);
  "Open in Maps" provides full detail.
- HEIC/AVIF decoding relies on macOS `sips` (private 0700 temp dir, deleted
  immediately).
- Vault item EXIF/AI/GPS/thumbnails are in-memory caches, rebuilt on unlock;
  no item removal / password change / export UI yet.
- Native dialogs cannot be automated by the driver; tests are unit tests plus
  manual driver checks.
- Metadata pane: EXIF tab for 3D models shows "Unknown image format" (expected —
  no EXIF in STL/OBJ/3MF).
