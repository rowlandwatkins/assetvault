# AssetVault aesthetic and design review — 2026-12-23

## Verdict

AssetVault has a **coherent, credible desktop-tool aesthetic**: a quiet neutral canvas, blue selection accents, consistent cards and badges, clear source/metadata regions, and useful light and dark themes. The default 1200×800 layout presents browsing and inspection well. The main design weakness is **narrow-window space allocation**, followed by dense metadata and a few ambiguous status summaries.

This is a visual and interaction review, not a security audit, a full accessibility certification, or a usability study with participants. Recommendations below are not implemented by this document.

## Local implementation follow-up — 2026-12-23

**Status: implemented and validated in the local development tree; maintainer review, push and release remain pending.** The captures below are the original **before** review, not after-fix evidence.

The local changes address the findings as follows:

- **Responsive layout:** the inspector yields below roughly 1000 px. A manual narrow inspector uses a session-only overlay flag, temporarily hides Sources, and restores them when closed without overriding an explicit Sources choice. Shared folder, vault and Discover grids use **2–5 columns**, targeting roughly 140 px cards; the offline Model Library retains its separate size slider. Very small cards suppress routine format/HDR labels while preserving GIF, 3D, AI and location cues.
- **Metadata and scrolling:** section headings collapse/expand, and metadata, Settings and Activity have independent scrollbars. Settings retains its action footer and shows a scroll hint.
- **Activity:** folder and vault scans report total faces plus **new/known clustering assignments**. “New” means an identity created for the current photo; “known” means an identity present before that photo. These are assignment counts, not accuracy scores. Local-task history is explicitly labeled **this session**.
- **Names and copy:** captions wrap to two lines and use middle elision; keyboard selection exposes the full-name pill. People counts and the edit hint are separate, long People names use middle elision, and map attribution/gesture help is split into two readable lines.
- **AI Browser correction:** Discover Models, Images and Videos now use the same responsive column logic. Hiding AI Browser Sources no longer forces the inspector open at narrow width.

### Validation and chosen alternatives

- **352 Rust tests passed, 0 failed, 4 ignored**; clippy passed with warnings denied. The relevant Python suites passed: **1 Natural Earth + 7 guide + 10 candidate + 5 manifest + 4 migration + 5 WebLI + 6 toolchain**.
- Fresh macOS GPUI captures verified 4 columns at 1200 px with both panels, 3 at 760 px automatically, 2 with the manual inspector, Sources restoration, 4-column narrow Discover, collapsible metadata, Settings scrolling, and map help.
- A real local scan of four synthetic portraits completed with **4 photos, 4 faces (2 new, 2 known)** and two People cards with two photos each. No personal images or public downloads were used.
- Sources remains manually controlled at narrow width rather than adding a second automatic overlay; the validated 760 px layout remains readable with Sources visible. Collapsible sections/scrollbars are used instead of sticky headers/scroll shadows, routine-badge suppression instead of icon-only badges, and two-line map help instead of a new popover.
- Native Open/Save/About panels, Windows/Linux rendering, every dark-mode surface, populated native-picker Library flows, destructive People operations, and real-target updater scenarios remain separate review work. No WCAG conformance or cross-platform visual certification is claimed.

### Optional Liquid Glass navigation prototype

**Status: local prototype only, disabled by default; maintainer review, real-window visual acceptance, push and release remain pending.**

- The normal Image Browser can optionally use `NSGlassEffectView` behind its activity rail and visible Sources panel on macOS 26+. Gallery, People, AI Browser, other workspaces, Reduce Transparency, Increase Contrast, and unavailable systems retain the opaque UI.
- The implementation uses a per-window retained native host below GPUI, content-mask clipping, flipped-coordinate conversion, and `Drop` cleanup. It has no global frame list. Manual host frames do not generate Auto Layout constraints, which previously caused AppKit to clamp a 760 px resize to 970 px.
- Window transparency changes only during GPUI paint. Settings actions and startup do not call transitions or native window APIs outside their allowed lifecycle.
- **355 tests passed with 4 ignored**. Linux and strict macOS clippy passed, Windows GNU compile passed, and the Mac debug build passed strict codesign.
- GPUI checks covered opt-in/out, exact 760 px resizing, narrow layout, Sources hide/show, light/dark appearance, AI Browser/People/Gallery switching, relaunch persistence, and Restore Default Layout. The restored off-state PNG was byte-identical to the original off-state (SHA-256 `01aba813585023385a36ffe4491b340487fa60641492e5882728cd2f5f3dae76`).
- Offscreen/driver captures verify layout and interaction but **do not prove desktop refraction**. Real-window visual acceptance by the maintainer is still required. Older-system fallback, Reduce Transparency, Increase Contrast, popover/content refraction, and multi-window behavior were not hardware-tested. This is not a release-ready effect or legal clearance.
- **Root-opacity follow-up — 2026-12-24:** the toggle and native host were active, but `WindowStateHost` painted `cx.theme().tokens.background` over the entire root surface, hiding the underlay. Base Root instance styling now overrides only that background while Glass is active and restores the theme surface on disable or workspace exit. **379 Linux tests and 369 macOS tests passed**, strict Linux/Mac Clippy and Mac build/strict codesign passed. GPUI alpha checks verified the 336 px navigation region, opaque People/content, return to Image Browser, a 238 px region at 760 px, relaunch persistence, dark mode, and byte-identical off-state restoration (SHA-256 `f278975df87403b8359f76888656d587662ba36e62dfe544699b319f90d9a4d9`). Transparent pixels appear black in offscreen RGB review copies because the native underlay is not composited; real-window refraction still requires maintainer visual acceptance.

### Activity tasks and downloads redesign

**Status: implemented and validated locally; maintainer review, native transfer testing, push and release remain pending.**

- Activity now has **Tasks** and **Downloads** tabs. Tasks covers media metadata, thumbnails, ML and vault imports; Downloads covers transfers, hashing and archives. Each tab has its own summary, ETA, scroll position, finished-job toggle and Clear history action.
- A concurrent run registry tracks total, started, processed, failed, skipped and cancelled work. Pending means queued, active and retryable unfinished work; Processed means successful completions only. Updates are idempotent: finished or cancelled runs cannot be overwritten by stale workers or guard cleanup.
- Rows include progress bars in files, bytes or model operations, with no fabricated percentage for indeterminate work. ETA uses recent throughput samples and the latest-finishing required active stage. The default drawer height is 360 px; saved height preferences remain respected.
- **364 tests passed with 4 ignored**, including concurrent aggregation, byte progress, per-tab clearing, cancellation, active-run retention and stale-worker regressions. Linux and strict macOS clippy passed, and Windows GNU compile passed.
- GPUI validation used a fresh 200-file synthetic library and a four-portrait ML scan. It verified live counters, an **about 1 min left** ETA, completed states, finished-job expansion, per-tab clearing, narrow/dark layouts, and cache-aware follow-up work limited to 10 HEIC metadata jobs. No public download was used; transfer-byte behavior is covered by direct registry tests rather than a live native transfer.

### Properties section animation

**Status: implemented and validated locally; maintainer review, push and release remain pending.**

- Metadata headings now group their rows and use a shared spring for chevron rotation, measured height, and opacity. Title text stays stable while the arrow rotates and the section reveals or collapses.
- Rows remain mounted during the transition, avoiding snapping. Fully collapsed content becomes invisible only at the endpoint, preserving measurement for reopening and keeping hidden rows out of the accessibility tree. Headings expose `aria-expanded`.
- The spring honors the existing Reduce Motion policy. Rapid reversal and independent Dates, Metadata, and Storage state were verified with consecutive GPUI frames, including partial clipping/fading and final restored layouts.
- **365 tests passed with 4 ignored**, including chevron angle coverage. Linux and strict macOS clippy passed, Windows GNU compile passed, and the Mac debug build passed strict codesign. Reduce Motion was not toggled at the OS level during this review.

### Properties icon tab bar

**Status: implemented and validated locally; maintainer review, push and release remain pending.**

- Replaced the File/EXIF/Tags text tabs with a **216 px centered segmented capsule** using Info, FileText, and Tags icons. The existing selection model and sliding indicator are preserved.
- Icon-only tabs have accessible names (`File`, `EXIF`, `Tags`) and native descriptive tooltips (`File summary`, `EXIF metadata`, `Model tags`). Medium sizing fits the existing 48 px tab slot without clipping.
- **366 tests passed with 4 ignored**, including tab icon/name/tooltip specifications and chevron coverage. Linux and strict macOS clippy passed, Windows GNU compile passed, and the Mac debug build passed strict codesign.
- GPUI checks verified all three selections, EXIF content, completed SigLIP and Danbooru tag results, both tooltips, accessible tab names and bounds, and light/dark contrast.

### Properties metadata layout refinements

**Status: implemented and validated locally; maintainer review, push and release remain pending.**

- Section headings are now quieter uppercase muted text with thin dividers after each section. Metadata labels are right-aligned, while values remain left-aligned for scanability.
- Long values use the text system’s normal and emergency grapheme wrapping instead of fixed 120-character truncation. UUIDs, unbroken hashes, and multiline text remain visible, and double-click still copies the complete value.
- **367 tests passed with 4 ignored**. Linux and strict macOS clippy passed, Windows GNU compile passed, and the Mac debug build passed strict codesign.
- A synthetic PNG verified wrapped UUID, SHA-256-length hash, and multiline text in File and EXIF views, collapsed sections, and dark mode. The clipboard SHA-256 matched the complete 283-character test value: `2c557dfa9bace4aa2a0df304b0b0bf50eba63c5e56d2a07ae8f9c43dbdf3a260`.

### Properties People/Faces tab

**Status: implemented and validated locally; maintainer review, native cross-platform review, push and release remain pending.**

- The properties capsule now has a fourth **People** icon with accessible name `People` and tooltip `People and faces`. Its width responds to the inspector (216–288 px), preserving the existing File/EXIF/Tags selection model and sliding indicator.
- The tab shows real detected-face thumbnails, detection scores, named/unknown totals and assignment state. It provides useful no-selection, empty and scanning states plus **Scan faces**, **Open People**, person filtering, **Edit person**, and **Add to Person** for an unassigned folder face. These actions reuse the existing People workspace, scan, filter and rename/merge flows.
- Folder crops load asynchronously. Encrypted vault crops decode from the unlocked session's in-memory records; app-wide caches are invalidated after scans, face edits and vault close, with a generation guard against stale asynchronous folder crops.
- **368 tests passed with 4 ignored**, including the People tab icon/name/tooltip assertions and Activity summary regression. Strict Linux/macOS clippy, Windows GNU compile, and the Mac debug build with strict codesign passed.
- GPUI verification covered empty and populated folders, no selection, rename, unassigned-face creation (saved as `Test Person` in the disposable SQLite index), and narrow light/dark layouts. At 760 px all four tab bounds remained visible and People was selected.
- A real encrypted-vault scan produced a decrypted portrait thumbnail with score **0.91** and a group photo with **seven distinct face thumbnails**. Renaming to `Vault Person` persisted across unlock/relaunch. No personal images or public downloads were used.
- Native Windows/Linux rendering and destructive People remove/merge operations were not exercised in this pass.

### Vault row and Activity compactness fixes

**Status: implemented and validated locally; maintainer review, push and release remain pending.**

- Long folder and vault names now consume only the available flex width and ellipsize instead of pushing row actions outside Sources. The close button has a fixed, non-shrinking slot. The previous long `people-vault-demo` fixture moved **Close vault** from clipped `x=255`, `visible=false` to **`x=204`, `visible=true`** on hover; the actual close action then removed the session successfully.
- Activity no longer renders **Tasks · Status** or **Downloads · Status** beneath the tabs. With no ETA, the summary row is absent; with an ETA, it reads only **About … left**. Per-row state labels and the table's Status column remain informative and unchanged.
- GPUI captures verified both empty Activity tabs and the corrected vault row/hover/close flow. The new regression test checks no-ETA omission and ETA wording without the redundant `Status` prefix.

### AI Browser video title-bar clearance

**Status: implemented and validated locally; real-window native-button acceptance, maintainer review, push and release remain pending.**

- The video detail returned a bare full-window page, bypassing the shared title bar and shell used by model details. Its Back button began at **`(8, 9.5)`**, inside the macOS traffic-light region.
- Video playback now uses the same `app_title_bar` and `render_shell` chrome as model details. The shared 51 px macOS title region remains above the player header and picture, with the activity rail retained.
- The same double-clicked PG video fixture was tested before and after. After the fix, Back moved to **`(88, 60.5)`**, the player reported **Pause (Space)** during playback, and Back returned to the results grid and its Play video action. **368 tests passed with 4 ignored**, strict Clippy and Windows GNU compile passed, and the Mac debug build passed strict codesign.
- The GPUI offscreen renderer does not include the native traffic-light buttons and cannot perform a real minimize/maximize click. Geometry and playback routing are verified, but **real-window visual observation and native button acceptance are still required**. Native **Windows GUI** playback/window-control review and Linux review also remain separate.

### Editable image text and keywords

**Status: implemented and validated locally; native Windows GUI/Linux, real-window acceptance and guide-image refreshes remain pending.**

- The Tags tab includes **Edit image text & keywords**, a modal with caption and comma-separated keyword inputs, current-value rendering, Save/Cancel actions and Escape handling. Captions are limited to 256 UTF-8 bytes; up to 32 keywords are allowed, each limited to 64 bytes and excluding the reserved `caption:` prefix.
- Folder text uses `version: 1` `*.assetvault-meta.json` sidecars written through a temporary file and atomic persist; missing version fields decode as version 1 for backward compatibility, and unsupported versions are rejected. Vault captions are split at UTF-8 boundaries into indexed `caption:NNNN:` concepts and reconstructed in order; keywords reuse existing concepts. Desired-set diffs add/remove only changes and `Library::set_concepts` applies them in one encrypted commit.
- **379 Linux tests and 369 macOS tests passed**, covering UTF-8 chunk round trips, explicit sidecar versioning and legacy decoding, sidecar persistence/validation, actual-only concept diffs and grouped vault updates. Strict Linux/macOS Clippy, Windows GNU compile, all 38 offline checks and Mac build/strict codesign passed.
- GPUI verified caption creation, editing and keyword removal in a folder sidecar, plus a long encrypted-vault caption reconstructed after relaunch. No plaintext vault sidecar or `inspector.json` was created.

### Manual missing-person workflow

**Status: implemented and validated locally; editable image text/keywords, native Windows GUI/Linux and real-window acceptance remain pending.**

- **Add missing person…** is available for empty and populated selections. It opens the selected folder image or decrypted vault preview and presents a draggable/resizable new face box with **Add face** and Cancel actions.
- Confirmation is disabled until the preview and image dimensions are ready, preventing empty rectangles from reaching the recognizer. The vault action uses the normal `show_vault_image` decryption path rather than merely resetting the gallery.
- Confirmed faces reuse the existing local detector/embedder and corrected-face clustering. Folder insertion shares the replacement helper and persists in SQLite; vault insertion appends to the encrypted face bundle and preserves existing cluster names.
- **374 Linux tests and 364 macOS tests passed**, including persistent folder insertion and vault append/cluster reuse. Strict Linux/macOS Clippy, Windows GNU compile and Mac build/strict codesign passed.
- GPUI created and named `Manual Person` in SQLite and added a second face to the encrypted `Vault Person` cluster. Both the folder record and the vault’s two-face count survived relaunch. Early preview and populated-state issues were fixed before acceptance.

### Inspector actions and adaptive labels

**Status: implemented and validated locally; manual missing-person and editable-text schema work, native Windows GUI/Linux and real-window acceptance remain pending.**

- `Storage` and `Other` now start collapsed to reduce metadata density. Section choices persist in `inspector.json`, alongside folder favourites keyed by canonical path. Vault favourites instead use the existing encrypted star records; no vault item paths or names are written to plaintext preferences.
- The File tab’s Name row has a favourite heart. Location rows offer map-overlay, system-Maps and coordinate-copy actions. Path/Vault rows offer reveal-in-file-manager and copy-path actions, while double-click copying remains unchanged.
- Empty People states now have a strong primary message, one primary action and a quieter secondary link for no selection, no indexed faces and scanning. Populated face rows are unchanged.
- Activity symbols use bounded per-symbol optical scales with matching slot sizes, avoiding both undersized sparkles and new clipping. Automatic narrow mode switches both rail width and label visibility below 1000 px; manual Hide activity names remains a force-compact override, and disabling automatic mode keeps labels at any width.
- **372 Linux tests and 362 macOS tests passed**, including preference round trips, optical bounds and automatic/manual width behavior. Strict Linux/macOS Clippy, Windows GNU compile, all 38 offline checks and Mac build/strict codesign passed.
- GPUI verified favourite and expanded-section persistence across relaunch, exact path clipboard contents, map overlay, and vault-star persistence with no plaintext `inspector.json`. Automatic mode produced compact icons and three columns at 760 px; disabling it restored full labels and two columns, also across relaunch.

### Labeled Activity rail and runtime SF Symbols

**Status: implemented and validated locally; native Windows GUI/Linux and older-system fallback review, maintainer review, push and release remain pending.**

- Activity names are shown by default beside blue icons. macOS uses host-supplied SF Symbols; missing symbols and other platforms use the existing Lucide catalog. No artwork is bundled and `gpui-macos` is not a dependency.
- A small clean-room AppKit path exports high-resolution host pixels on the main thread. A background executor traces their alpha mask into genuine SVG paths with `vtracer`, preserving faint hierarchical details and aspect ratio. GPUI renders those paths directly at any scale; no raster image is embedded. Expanded viewBoxes protect path edges, while a separate content-box fix addresses the remaining invisible clipping line: default normal-button padding left only 16 px for a 24 px child in a 36 px compact button. Reducing inner padding to 4 px per side leaves 28 px of content and preserves the 36 px hit target; the same correction applies to title-bar toggles. Zoomed labeled, compact and dark-compact captures confirm complete circles and gear teeth. Pending/ready caching shows Lucide until the SVG is ready or if export/tracing fails. Raw SVG also requires an explicit GPUI text color to paint.
- The first luminance-based trace dropped the faint Help ring. Alpha-mask tracing with a high threshold fixed it; light and dark captures now show every rail symbol, including Help and the alternate Sun/Moon action.
- **Settings → Layout → Hide activity names** switches between the 176 px labeled rail and the existing compact rail (80 px on macOS, 52 px elsewhere). The preference persists across relaunches; Restore Default Layout/Defaults shows names again. Accessibility names, tooltips and actions are unchanged.
- Shell geometry, title-bar insets, panel dragging/layout and Liquid Glass bounds all use the selected width. A separate animated-width query preserves whole-rail collapse behavior.
- **370 tests passed with 4 ignored**, including labeled/compact width, persistence/reset coverage, and regressions proving real SVG paths, AssetVault blue, 2:1 aspect preservation and padded viewBoxes. Strict Linux/macOS Clippy, Windows GNU compile and Mac build/strict codesign passed. Rust notices are complete at **842 package versions / 504 texts / zero unresolved**, including canonical Apache-2.0 evidence for `flo_curves 0.3.1`'s declared licence, and all **26 playback-input hashes** match.
- GPUI verified full labels, blue symbols in light/dark mode, compact mode and relaunch persistence, AI Browser/People selection, whole-rail hide/show, and Liquid Glass reset. Restored dark and Glass-reset captures were byte-identical. At 760 px, labeled mode uses two grid columns and compact mode three; labeled mode also compresses some toolbar actions, so compact mode remains the space-saving alternative.
- Native **Windows GUI** and Linux rendering, older-macOS symbol fallback, and real-window Glass refraction were not validated. Offscreen captures verify layout and interaction only.

### Title-bar toggle icon sizing

**Status: implemented and validated locally; maintainer review, push and release remain pending.**

- Collapse/open glyphs are reduced from **27 px to 22 px**, matching the activity rail instead of giving the title-bar controls extra visual weight. The **36×36 px hit targets** and 51 px title bar are unchanged.
- The button framework scales icons passed through `Button::icon`, so the smaller glyph is rendered as a child with an explicit 36 px button frame. This preserves the hit area and accessibility behavior.
- GPUI verified both toggle bounds and actions. An initial child-glyph version reported a 22 px-high button; the explicit frame corrected it before acceptance. The independent title-bar change passed **368 tests with 4 ignored**, strict Clippy and Mac build/codesign.

## Capture and coverage

- **53 curated screens/states** are in [`assets/design-review-2026-12-23/`](../assets/design-review-2026-12-23/), with source and output SHA-256 hashes in [`manifest.json`](../assets/design-review-2026-12-23/manifest.json).
- Contact sheets: [complete set](../assets/design-review-2026-12-23/contact-00-all.jpg), [browser and metadata](../assets/design-review-2026-12-23/contact-01-browser.jpg), [formats and vaults](../assets/design-review-2026-12-23/contact-02-formats-vaults.jpg), [People](../assets/design-review-2026-12-23/contact-03-people.jpg), [AI Browser](../assets/design-review-2026-12-23/contact-04-ai.jpg), and [Library, Activity, Archive and responsive layouts](../assets/design-review-2026-12-23/contact-05-library-activity-responsive.jpg).
- Captured on an Apple silicon Mac debug build from the v0.5.4 application commit `5aa36a2330fda556bd140814345f676374135d1cc2f7dbef0ce56e9af7e97085`, using `GPUI_KIT_DRIVER=stdin`. Standard 2400×1602 frames and variable-size responsive frames were fitted to 900×600 JPEGs.
- All captures used scratch `HOME`/XDG directories, original synthetic images, encrypted demo vaults, a fictional loopback AI catalogue, and synthetic offline records. **No personal files, public downloads, screencapture, AppleScript, or CGEvent automation were used.**

### Explicit limitations

The following were **not** captured and are not silently treated as reviewed:

- Native macOS Open/Save panels and the native About menu dialog. The GPUI driver captures the app window, not those native surfaces. The New Vault and Add Photos actions did not expose a capturable panel.
- Populated Model Library and archive-destination selection. The Library root requires the native folder picker. The empty Library chooser and Archive review form are captured instead.
- Windows and Linux rendering, native Windows dialogs, real downloads, destructive People remove/merge operations, and every dark-mode map/dialog. Dark mode was verified on the main grid, not asserted for every surface.
- Real user data and a participant usability study. The People clusters are synthetic and should not be used to judge recognition quality.

## What works well

### Visual system and hierarchy

- The three-region browser is easy to understand: sources on the left, media in the center, metadata on the right, and Activity/status along the bottom. Open/New, search, sort, and Display Options have consistent placement.
- Neutral surfaces let the media lead. Blue selection rings, rounded cards, restrained dividers, and color-coded format badges form a consistent visual language in both themes ([overview](../assets/design-review-2026-12-23/01-overview.jpg), [dark mode](../assets/design-review-2026-12-23/25c-dark-mode.jpg)).
- The gallery uses a quiet black backdrop, a useful filmstrip, clear zoom/fit controls, and File/EXIF/Tags tabs. The map adds a marker, scale, north indicator, attribution, Open in Maps, and Close rather than trapping the user ([gallery](../assets/design-review-2026-12-23/07b-viewer-inspector.jpg), [map](../assets/design-review-2026-12-23/10b-map-overlay.jpg)).
- Empty states are specific and actionable: no search results, no videos, no people, no folder images, no activity, and the offline Library chooser all explain the next step instead of showing a blank panel.

### Workflow clarity

- AI Browser separates Discover/Library, Models/Images/Videos, filters, details, tags, and creator context. Tag Viewer and User Viewer retain **Back** and **Refresh**, which preserves orientation ([AI Browser](../assets/design-review-2026-12-23/contact-04-ai.jpg)).
- People makes local processing and editing visible: empty state, completed clusters, person filter, gallery boxes, context menu, and inline rename are all understandable ([People](../assets/design-review-2026-12-23/contact-03-people.jpg)).
- Archive review states SHA-256 requirements, metadata-only behavior, missing-file behavior, and the fact that archives are unencrypted. Start is correctly disabled until a library folder exists ([Archive review](../assets/design-review-2026-12-23/48-archive-model.jpg), [additive archive](../assets/design-review-2026-12-23/49-archive-add-missing.jpg)).
- Hiding the inspector and then sources at 760 px substantially improves thumbnail size and filename readability ([inspector hidden](../assets/design-review-2026-12-23/52b-responsive-760-inspector-hidden.jpg), [both hidden](../assets/design-review-2026-12-23/52c-responsive-760-panels-hidden.jpg)).

## Prioritized findings and recommendations

| Priority | Finding and evidence | Recommendation |
|---|---|---|
| **P1 — narrow layout** | At 760 px, five columns + 160 px sources + 300 px inspector leave extremely small cards. Badges cover much of the image and filenames collapse to a few characters ([default](../assets/design-review-2026-12-23/52-responsive-760.jpg)). | Make responsiveness structural, not just manual. Collapse the inspector to an overlay below roughly 1000 px and sources below roughly 800 px; use 2–3 columns at the smallest widths or a list view. Hide secondary badges before hiding the image itself. The hidden-panel captures show the improvement. |
| **P1 — metadata density** | Generation metadata, face-backend details, format counts, and settings helpers are small and extend below the fold ([AI details](../assets/design-review-2026-12-23/35-ai-details.jpg), [Image Browser settings](../assets/design-review-2026-12-23/06-settings-image-browser.jpg)). | Use collapsible groups, shorter helper text, stronger secondary-text contrast, sticky section headers and a persistent Done/action footer. Add a visible scroll fade or scrollbar affordance. Show the first few formats with a “more” expansion instead of pushing AI indicators off-screen. |
| **P2 — Activity meaning** | Activity says `Completed · 34 photos · 0 face(s)` even though earlier captures contain faces ([Activity](../assets/design-review-2026-12-23/47d-activity-tags.jpg)). It is unclear whether zero means new, total, or failed detection. History also resets between sessions. | Separate **processed**, **new faces**, and **known faces**: for example, `34 scanned · 0 new · 18 known`. Label history **This session** and explain that it is not persistent. |
| **P2 — long names and paths** | Filenames ellipsize heavily at narrow widths, and the long vault name approaches the sidebar edge ([portrait overview](../assets/design-review-2026-12-23/01b-portrait-overview.jpg), [760 px](../assets/design-review-2026-12-23/52-responsive-760.jpg)). | Offer two-line names, middle elision for paths, and full-name focus/hover pills. Let the sources pane become an overlay instead of permanently sacrificing grid width. Verify keyboard-focus equivalents to hover. |
| **P2 — scroll and dialog affordance** | Guide sections and settings continue below the visible area, but the scroll affordance is subtle ([Guide](../assets/design-review-2026-12-23/24-user-guide.jpg), [Updates](../assets/design-review-2026-12-23/46b-settings-updates.jpg)). | Add scroll shadows or a visible scrollbar, sticky dialog actions, and clear section navigation. Keep primary actions visible without hiding the content that explains them. |
| **P3 — badge density** | Format, AI, GPS, and HDR badges occupy much of a small thumbnail ([760 px](../assets/design-review-2026-12-23/52-responsive-760.jpg)). | Use compact icon-only badges at small sizes, prioritize AI/GPS/3D over routine format labels, and adapt badge visibility to available width. Preserve the existing manual display options. |
| **P3 — People card copy** | `Unnamed person` and the combined count/edit hint wrap into dense two-line blocks ([People](../assets/design-review-2026-12-23/28-people-scanned.jpg)). | Put counts on one metadata line and the edit action in a separate hint or pencil tooltip. Evaluate naming and clustering with real data; the synthetic 16+2 grouping is a fixture limitation, not evidence of a visual defect. |
| **P3 — map instructions** | The overlay’s coordinate/gesture line is long and small ([map](../assets/design-review-2026-12-23/10b-map-overlay.jpg)). | Split coordinates from gesture help, move shortcuts into a concise help popover, and retain scale, north, attribution, and Close at readable sizes. |

## Responsive design detail

The 900 px and 1600 px layouts remain coherent, and the wide grid uses available width rather than leaving a dead right column ([900 px](../assets/design-review-2026-12-23/51-responsive-900.jpg), [1600 px](../assets/design-review-2026-12-23/53-wide.jpg)). The problem is specifically the default narrow composition:

1. **Default 760 px:** both panels remain open and the media becomes secondary to badges and metadata.
2. **Inspector hidden:** cards and filenames immediately become more useful.
3. **Both panels hidden:** the grid is comfortable, proving that overlay/drawer behavior is a better narrow-screen default than permanent regions.

The best fix is therefore not simply “more columns.” It is **progressive disclosure**: preserve the three-pane layout when space permits, then convert metadata and sources to overlays as width decreases.

## Accessibility and cross-platform follow-up

- Recheck text contrast and hit targets at native size, especially muted helper text, small badges, checkbox rows, and filmstrip controls. This review does not claim WCAG conformance.
- Verify visible keyboard focus, arrow navigation, Escape behavior, and focus return after every modal. Hover-only filenames need a keyboard/touch equivalent.
- Repeat the capture and review on Windows and Linux before calling the design cross-platform. macOS alone does not establish native-menu, font, DPI, or window-manager consistency.
- Manually review native Open/Save panels and About, then populate Model Library through the native picker. Those are coverage gaps in this capture process, not evidence that the screens are absent or broken.
- Include dark map, dark gallery dialogs, and dark archive/settings screens in the next pass.

## Suggested order of work

1. Fix narrow-window panel behavior and badge density first.
2. Clarify Activity counts and session lifetime.
3. Reduce metadata density and improve scroll/focus affordances.
4. Improve long-name handling and People card copy.
5. Complete native-panel, Windows/Linux, and remaining dark-mode reviews before changing the visual system more broadly.
