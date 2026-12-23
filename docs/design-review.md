# AssetVault design review

> **Current visual review — 2026-12-23:** see the [53-screen aesthetic and design review](design-review-2026-12-23.md), with curated captures, contact sheets, prioritized findings, responsive comparisons, and explicit native-panel/cross-platform coverage limits. This older review is retained as historical direction.

**Scope:** the 14 images in `assets/guide/` and the README. This is a visual review, not a usability test or security audit. The screenshots are 900 × 601; check type sizes, hit targets and contrast at native resolution before drawing conclusions about accessibility.

## Direction

Keep the three-pane Mac layout: sources, assets, inspector. The main problem is competition for attention, not missing functionality. A user looking for one photograph should see the photograph before its format, filename or coordinates. A user inspecting that file should be able to find and copy the exact technical details without opening another app. Encrypted content should look familiar but have unmistakable lock state and controls.

Aim for Finder's navigation, Photos' emphasis on images and Preview's inspection tools. Keep local browsing, offline maps, encrypted storage and lightweight 3D viewing distinct from a cloud library or editor.

## Recommendations by workflow

### Browse and search (01–03, 08, 14)

- Give the active source a title. Consolidate navigation, search, sort, display options and inspector visibility in the toolbar where space allows. Explore macOS title-bar integration, back/forward, resizable panes and a thumbnail size slider in the status bar. Keep the item count, selection and progress visible.
- Quiet the grid: rounded thumbnails, consistent gutters, centred filenames without grey strips, a clear selection ring that survives hover, and coordinates only on hover. Avoid repeating JPG on hundreds of cards. Make ordinary formats optional; keep AI, GPS, GIF and 3D cues distinct. Offer filename visibility, fit vs crop, and eventually list and justified gallery views. Check panoramic images and long names.
- In the sidebar separate commands from sources. Put creation actions by section headings, use rounded selection rows, folder icons and collapsible groups. Consider recent folders, favourites and smart collections scoped to the active source. Never include locked vault results.
- Add removable filters for format, media type, date, dimensions, location, AI indicators and camera before introducing a query language. Preserve the result count and easy reset.
- Use system typography and semantic theme colours. Start with 13–14 px navigation, 12 px captions, 17–20 px titles and a 4/8/12/16/24 px spacing scale. Distinguish charcoal panels from the canvas in dark mode; favour a system appearance default. Check keyboard focus, contrast and narrow windows in both themes.

### Inspect and locate (06–07)

- Lead with filename, format, size and pixel dimensions. Group file, camera, exposure and location information; reduce table rules. Add discoverable copy actions, Reveal in Finder and readable dates while preserving exact timestamps and full values for copy.
- Describe AI metadata and filename matches as **indicators**, never proof of origin. Distinguish pending or unavailable analysis from no matches. Consider expandable evidence.
- Keep the offline map. Add boundaries, labels, reset and zoom controls, coordinate copy and offline place names where feasible. Consider a Places view with clustered photos and a filmstrip. External map lookups must remain an explicit user choice.

### View images and models (04–05, 11)

- Use a quiet backdrop, top-left close control, side navigation and a floating, auto-hiding footer with position, zoom percentage, fit and actual size. Keep keyboard access even when controls hide. Consider an in-view inspector, filmstrip, slideshow and side-by-side comparison.
- For models use a neutral studio backdrop, orientation axes, reset and standard views. Consider optional grid, wireframe, mesh counts and dimensions only when units are known. Keep this a viewer, not an editor.

### Vaults (09–11)

- Name the vault prominently in the unlock dialog. Add password visibility, Caps Lock feedback, inline errors and busy feedback. Keep sidebar and header padlocks consistent. Expose Lock Vault separately from removing a remembered vault. Explain copy vs move, backup, recovery and external application risks.
- Before offering lock-all, automatic locking on sleep/inactivity, optional focus-loss locking or Touch ID, review session lifetime, in-flight work, previews, plaintext temporary files, caches, search and clipboard behaviour. Test that late background results cannot repopulate locked views. Do not imply security guarantees based on a padlock icon.
- Consider metadata-stripped export, especially GPS removal. Avoid sending vault data to external services implicitly.

### About and guide (12–13)

Use a short product description and links to help, privacy and licences. Make guide images enlargeable; add numbered callouts, task-oriented steps and shortcuts. Retain synthetic fixtures for regression coverage, but use licensed real photographs in varied aspect ratios for showcase images. Capture UI at Retina resolution in lossless PNG; remove personal paths and real GPS data.

## Follow-up: multiple workspaces

**Decision:** use the [vertical activity bar and workspace shell](workspace-architecture.md). That record distinguishes the current implementation from future docking, toolbar and workspace proposals.

The Image Browser and AI Browser are the implemented workspaces; the product is broader than either. Next candidates are an offline Civitai archive and a 3D printing asset manager. Use Lightroom and ACDSee as references for separating persistent application navigation from tools that only make sense in one workspace.

Keep global source and workspace controls on the main bar. Test a second row for local commands using the Image Browser’s optional search/sort row. Keep the current search width and use an icon for quick display options. Before introducing movable toolbars, test which command groups users want to move. Store placements per workspace, offer a reset, and never carry vault search contents into online workspaces.

Mac feedback: slider movement, the pixel readout, single-click reset and persistence after restarting worked well. Use cropped thumbnails by default with all five caption and indicator switches on. Preserve previous explicit preferences.

## Delivery order and acceptance

1. **Visual polish:** grid, toolbar, sidebar and inspector. Compare folders and vaults with ordinary images, GIF, 3D, GPS and AI markers. Check long names, selection, hover, scrolling, resizing and search in both themes.
2. **Mac interactions:** toolbar consolidation, size slider, viewer controls, shortcuts, menus, empty/error states and accessibility. Verify keyboard-only operation and focus restoration after overlays.
3. **Vault identity and privacy:** lifecycle review and explicit lock controls, then automation and export. Exercise locking during imports, scans and previews before claiming completion.
4. **Extensions:** smart collections, filters, Places, comparison, duplicate detection, richer 3D controls and showcase documentation. Evaluate local OCR and similarity search only if storage and privacy costs are justified.

These are proposals, not a feature list. Track implementation in [TASKS.md](../TASKS.md) and verification in [progress.md](progress.md).
