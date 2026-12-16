# AssetVault progress

## Workspace shell and browsing controls

| Area | Implementation and verification |
| --- | --- |
| AssetVault icon | [SVG master](../assets/icon.svg) with stacked tiles, keyhole and dial. `assets/icon-256.png` is embedded in About; `resources/AppIcon.icns` supplies the macOS bundle with 16–1024 px artwork. Previewed at 16, 32, 64 and 256 px. |
| [Application shell](workspace-architecture.md) | First workspace: Image Browser. The activity bar toggles sources and opens Settings and Help. At narrow widths sources and inspector share space. |
| Folder and vault grids | Wider gutters, rounded images, centred captions without grey strips, selection retained on hover. GIF and 3D remain visible when other format badges are hidden. |
| Display preferences | Shared 88–240 px slider, live pixel value with one-click reset and keyboard sizing, fit vs crop, and independent caption, extension and badge options. Settings persist across launches. |
| Image Browser settings | ⌘, or sliders icon → Settings. Shares the quick-menu options, adds Restore Defaults and optional separate search/sort row. New profiles use cropped thumbnails with all five visibility switches on. |
| Mac title bar | Dedicated 34-point title bar with global appearance control at the far right, above the workspace toolbar. The persistent toggle hides the activity bar independently of the source list. Rebuilt and verified the Apple Silicon bundle; native dragging and clicks need retesting. |
| Resizable panels | GPUI dividers, saved widths and visibility, independent double-click resets and Restore Default Layout. Linux driver verified both drags, restart, double-clicks and Settings reset. |
| Grid and rail polish | Larger, toolbar-aligned activity icons; inset sidebar rows; centred columns with gaps only between cards. A 660 px grid now accommodates five 120 px cards. |
| Source overview | A tab-free inspector shows whole-source counts, size, formats, GPS and AI indicators. File/EXIF slides in for an item and retains the last tab. Linux driver checked overview → File → EXIF → Esc with sample images. Esc in the grid returns to the overview. Vault summaries are session-only. |
| Gallery | Folder and vault items share a solid canvas, bounded filmstrip, optional inspector and immersive mode. Linux GPUI driver verified folder navigation, inspector, immersive mode, strip selection and returning to the grid. Confirmed 100% stays fixed when hiding the strip. Mac screenshots reviewed; user confirmed both gallery dividers. |
| [Unlocked vault search](search-and-indexing.md) | Per-session filename query and four sort keys. Shared results for grid, inspector and gallery; whole-vault overview. Linux driver verified unlock, Ctrl+F, reverse order, filtered navigation, zero matches and clearing. The synthetic vault checksum remained unchanged and neither query appeared in the isolated settings or cache directories. User approved the Mac build. |
| Gallery refinements | Grouped controls, visible Fit/1:1 and panel states, 180 ms slides, independent inspector width and filmstrip size. Linux driver verified dragging both, restart, double-click resets and hiding both at 100%. Window → Toggle Full Screen (⌃⌘F) uses the native window action; Mac transition not yet manually verified. |
| Image orientation | Apply decoder orientation for generated thumbnails and in-memory viewing, and use oriented dimensions for zoom. A synthetic HEIC conversion on Mac preserved EXIF orientation 6 in the JPEG output. |
| Status bar | Folder scanning, filtered counts and processing progress no longer duplicate toolbar content. The bar shows counts and percentage after 400 ms without delaying thumbnail generation. |
| Navigation | Current source title, toolbar format toggle, folder icons and roomier sidebar rows. Vault header uses the same session state as its sidebar padlock. |
| Inspector | `src/inspector.rs` shares File fields across both views and sources. Adds orientation-aware source dimensions and aspect ratio, or labelled EXIF pixel counts if the original decoder is unavailable. No preview-size substitution. |

**Test Suite:** `cargo test --offline` on Linux and `cargo test --locked` on macOS each reported 165 passed, 0 failed, 3 ignored (performance measurements). Vault search tests cover duplicate names, filtered selection, sorting, import and separate sessions. New coverage: viewport limits, count formatting, aspect ratio and EXIF dimensions. Gallery tests cover navigation, visible strip bounds, zoom/pan geometry and layout persistence. Panel tests cover divider coordinates, viewport constraints, narrow-window priority, saved dimensions and reset scope. Includes tests for settings round trips, invalid data, size limits, caption handling, badge defaults and unavailable AI results.

**Linux visual check:** Built offline and used the GPUI driver plus Xvfb window captures at 1000 × 680 and 480 × 480. Confirmed the rail icons, sidebar click and Ctrl+1, Settings and Help. Fixed missing icons and the clipped guide. The Linux driver does not provide native screenshot capture.

**macOS build (with resizable panels):** Apple Silicon release bundle built successfully. `plutil` validated the Info.plist and `codesign --verify --deep --strict` verified the ad-hoc signature.

**Mac feedback:** Smooth resizing, live pixel display, one-click reset and size persistence confirmed by the user.

**Limitations:** Existing vault thumbnails without EXIF information are not regenerated. Newly versioned folder thumbnails are generated on demand; earlier cache files may remain on disk. The new grid and overview await Mac visual review. The user accepted the initial workspace shell on Mac. Check dragging, double-click and menu access on Mac, including a photo with a GPS map and a narrow window. User confirmed the earlier Settings dialog and optional search row. Check narrow toolbar layouts, caption clipping, virtual grid alignment, padlock states and both appearances against the [review checklist](design-review.md#delivery-order-and-acceptance). The guide screenshots predate these changes. No vault lock or storage behaviour changed.
