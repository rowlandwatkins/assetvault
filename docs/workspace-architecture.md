# AssetVault workspace architecture

**Decision:** use a hideable vertical activity bar, separate from the active workspace’s source list. Image Browser and AI Browser are the current workspaces. Keep working features available throughout the migration; do not ship placeholders for future modules.

This record extends the [design review](design-review.md). The [Longbridge desktop reference](https://github.com/user-attachments/assets/e1ecb9c3-2dd3-431e-bd97-5a819c30e551) illustrates the hierarchy, not proof of specific docking behaviours. Borrow the separation of tools from Longbridge, asset workflows from Lightroom and ACDSee, and navigation conventions from Finder and Photos. Retain AssetVault’s light/dark appearance, generous image area and local-first behaviour rather than the density of a trading terminal.

## Application shell

```text
┌───────┬─────────────────────────────────────────────────────────────┐
│Images │ Global commands · active source · display and appearance    │
│       ├─────────────────────────────────────────────────────────────┤
│       │ Optional workspace commands: source search · sort           │
│       ├────────────┬───────────────────────────────┬────────────────┤
│       │ Sources    │ Primary content               │ Inspector      │
│       │            │                               │                │
│       │ Folders    │ Grid, viewer or project       │ Selection info │
│       │ Vaults     │                               │                │
│       │            ├───────────────────────────────┤                │
│       │            │ Optional tools (future)       │                │
│Settings├───────────┴───────────────────────────────┴────────────────┤
│ Help  │ Item count · progress · thumbnail size                      │
└───────┴─────────────────────────────────────────────────────────────┘
```

### First implementation

- `src/shell.rs` composes the rail and one workspace. On macOS the rail is 80 points wide and extends behind the native traffic lights. A transparent title bar lets the right divider reach the top edge. A separate 34-point application title bar contains the activity toggle and draggable title. The global light/dark appearance toggle sits at the bottom of the activity rail, under User Guide. The workspace toolbar sits below it: GPUI Toolbar consumes mouse presses even on empty areas and must not wrap the drag region. When the rail is hidden, keep its native button inset only on the title row. Other platforms keep a 52-pixel rail and system title bar. Minimum window width reserves 428 logical pixels for workspace content in either layout. The active Images icon has a rounded highlight. Clicking it or pressing ⌘1 (Ctrl+1 on Linux) toggles the source list, not the current folder, vault session or selection. The existing View → Toggle Sidebar command remains. Settings, User Guide and the appearance toggle sit at the bottom with tooltips and accessible names. Modal dialogs cover the active view.
- `src/gallery.rs` is a view of Image Browser, not a second workspace. It replaces the rail and grid, retaining the Mac title bar outside immersive mode. It uses the current folder results or vault order, renders one active item and a viewport-sized range of cached thumbnails, and reuses the File/EXIF inspector. The strip and inspector persist visibility and dimensions separately from the browser. `src/panels.rs` shares GPUI resize handles, with a vertical axis for the filmstrip. Animate the visible fraction of each panel, not the pointer position or saved size. The canvas uses the same sampled dimensions for pan and zoom. Immersive mode is temporary and independent of native full screen. Returning reveals the current selection in the grid. In this context ⌘1 means actual pixels rather than Sources. Vault thumbnails stay in memory; the gallery does not create a second disk cache.
- The workspace keeps its toolbar, optional second search/sort row, sources, grid, inspector and status bar. The activity button replaces the redundant status-bar source toggle. At narrow widths give sources priority over the inspector; explicitly opening the inspector can collapse sources. Calculate grid columns and inspector position from the remaining width, not the full window. Constrain the rendered thumbnail width when necessary without changing its saved size.
- GPUI Kit’s default component assets lack some icons. Load the bundled Lucide catalog to keep Images, Help and Display Options visible. No remote icon loading is needed.
- Settings → Image Browser and the display menu share a single preference model. User feedback confirmed the search width, continuous resizing, live size label, one-click 120 px reset and persistence. Default to square crops, all caption/indicator switches on and a single toolbar. Keep **Put search and sort on a second bar** optional. Folder and vault controls share layout but not editor state. [Vault search](search-and-indexing.md) uses a session-local view of the unlocked catalogue. Don’t overwrite preferences saved by earlier builds.

### Proposed interactions as workspaces arrive

- An inactive workspace button selects that workspace; clicking the active one toggles its sources. Use stable action IDs, accessible labels, shortcut hints and a visible selection cue. Keep Settings and Help fixed; consider hiding/reordering workspace buttons and a queue count badge later.
- ⌘1 belongs to Images; AI Browser is opened from the activity bar. Future candidates: ⌘2 AI Browser, ⌘3 3D Assets, ⌘4 Favourites. Only bind shortcuts to real features. Favourites may be a collection rather than its own workspace. Activity is already a bottom drawer.
- Keep the main bar for global navigation, back/forward, open/new and application commands. Add global search only once its scope is explicit. Workspace commands include local search, sorting, filters, display, selection, archive/export or 3D controls. Never send a folder query to a remote service implicitly.
- Status communicates item counts and background work; avoid duplicating progress in toolbars. Keep the 400 ms progress delay. Open the optional bottom panel only when needed, collapsed by default for Images.

## Workspace responsibilities (roadmap, not shipped features)

| Workspace | Sources and centre | Inspector and secondary tools |
| --- | --- | --- |
| Image Browser | Folders, vaults, recent, favourites, collections, Places; grid, full-screen viewer, filters, comparison | File, EXIF, camera, AI evidence, GPS/map; optional filmstrip, histogram, related files and duplicate review |
| Civitai | Separate remote discovery, creators and collections from a searchable offline archive. Models, images, resources and versions; filters for type, base and ordering | Creator, source, licence, previews, descriptions, generation parameters, versions, dependencies, sizes and hashes; queue, history, resume, integrity checks and update/duplicate detection |
| 3D printing assets | Local libraries, projects and parts; STL, OBJ, 3MF; grid and interactive viewport; versions and related files | Dimensions with known units, volume, surface area, mesh counts, materials, source, licence, assembly notes, profiles and explicit open-in-slicer action |

A logical asset can comprise many files. Keep project identity separate from a single path: a printable design might contain parts, assembly instructions, photographs, hardware lists and print profiles; an archived model might contain versions, previews, metadata and licences. Do not require an indexed database just to open an ordinary image folder. Keep the Civitai archive usable without the network or a remote account.

## State, storage and privacy

- The shell owns navigation and shared services. Workspace state should survive switching: source, selected asset, scroll anchor, query, filters, order, inspector tab, panel sizes and thumbnail size. Keep these in memory by default. Persist only appropriate preferences and layout, keyed by stable workspace ID, not a global last-view record. Migrate existing `display.json` preferences into the Image Browser if the schema changes.
- Example acceptance test: browse a large folder, select a file halfway down, start a download elsewhere, inspect a 3D project, then return to the same selection and scroll position. Background jobs belong to services, not visible panels. Route completion by stable source and generation, not whichever workspace is visible.
- **Recommendation:** vaults are a storage capability across workspaces, not a fourth content type. Keep existing encrypted format and lifecycle unchanged during shell work. Require explicit consent for exporting, external applications or network access. Never leak private queries, previews, paths or metadata into other workspaces, persisted layouts, regular caches or online search. Locking must invalidate sensitive state and stale job results, even in hidden workspaces. Review temporary files and reader lifetimes before adding automatic locking.

## AI Browser modes

Discover and Library share one activity-bar workspace and a model card width preference. Discover owns the online catalogue and Civitai scope. Library owns a session-only folder scan, local query, grouped version cards, scroll position and in-memory thumbnails. File → Model Library (⇧⌘L) enters directly without requesting the catalogue. The record viewer is shared with Image Browser → Open. Switching modes is not a transfer cancellation or vault lock. See [AI Browser design](ai-browser-design.md).

## Shared Activity panel

The bottom Activity drawer is distinct from the vertical activity bar. Both browser status bars and the media download form control the same session queue. It starts closed; a submitted job opens it. Its GPUI divider stores the desired height independently of viewport clamping. Double-click and Restore Default Layout reset the height. Galleries omit the drawer while jobs continue. Confirming an individual model file from detail returns to the grid so the shared drawer is visible. Media downloads, model downloads, coordinated version archives and local checksum verification use the same serial queue. Successful archives trigger a rescan only if the destination library is still open. A record shows verification status and cancellation inline while open; closing it leaves the job running in Activity. See [AI Browser stages 4–8](ai-browser-design.md) for transfer and verification semantics.

## Panels and toolbar customisation

**Image Browser implementation:** `src/panels.rs` uses GPUI’s standalone `resize_handle` on each animated side panel. This keeps the virtual grid, inspector map and toggle position tied to one layout calculation. Panel width constraints are 140–420 px for sources and 260–600 px for the inspector, subject to available space. Preserve 120 px for content plus grid padding. Persist desired widths at drag end and explicit visibility changes, not temporary window constraints. **Restore Default Layout** also returns search to the main bar but preserves thumbnail settings.

Resizable content panels and movable command groups are different features. Start with bounded source and inspector widths, then a collapsed bottom area. Persist dimensions and visibility per workspace with **Restore Default Layout**; clamp restored sizes against the current viewport. Next evaluate moving the inspector left or right, tabbing panel tools and docking below content. Only then consider dragging, hiding and reordering command groups: Navigation, File, Search, Sort, Filters, Display, Selection, Downloads and 3D. Provide keyboard-accessible alternatives. Avoid arbitrary button-level customisation until there is a demonstrated need.

**GPUI 1.0.0 source investigation:** `gpui-component` exposes `resizable`, `dock`, `sidebar`, `tab`, `table`, `toolbar`, `status_bar`, `slider` and `checkbox`. For future grouped panels, consider `h_resizable`, `v_resizable`, `resizable_panel`, `size_range`, `on_resize` and `ResizableState::sizes`. For docking inspect the component `Panel` adapter and `gpui-base` `DockArea::dump` / `load`, `DockAreaState` and panel registry. Verify focus, panel identities, restore after a missing panel, resize performance and responsive grid reflow before replacing existing animations. These APIs do not establish support for movable command groups; test those separately. Avoid a custom docking framework unless the prototype demonstrates a gap.

## Settings and source organisation

Grow Settings only with functioning sections. Candidate groups: Application (General, Appearance, Workspace Layout, Keyboard Shortcuts); Workspaces (Images, Civitai, 3D); Storage (Libraries, Vaults, Downloads, Cache); System (Privacy, Advanced, About). A future workspace can prefer larger uncropped model previews without changing Image Browser defaults. Layout reset should not reset content or unrelated settings.

Extract incrementally from `src/main.rs`. Keep startup and action wiring small, shared shell composition in `shell`, workspace-specific browsing and inspectors in `workspaces/images`, `workspaces/civitai` and `workspaces/models` as they materialise. Extract reusable grid, thumbnail, search, metadata and progress components once their interfaces are stable. Keep settings separate from workspace session state. Reuse `media` and `vault`; introduce shared storage and job interfaces when a second consumer needs them. Avoid empty modules or a speculative plugin API.

## Delivery and verification

1. **Shell:** activity rail, Image Browser, Settings and Help. Verify both appearances, tooltips, shortcuts, overlay coverage, sidebar reflow, toolbar variants and narrow windows. Confirm Mac-specific behaviour after the Mac is available.
2. **Panels:** prototype resizable sources and inspector, optional bottom panel, layout persistence/reset and workspace-specific toolbar placement. Test keyboard focus and recovery at minimum width.
3. **Image Browser:** improve inspector and viewer, multi-selection, favourites, filters, Places and vault management. See the [review](design-review.md) for interaction details.
4. **Additional workspaces:** validate a second workspace’s state retention before committing to broader abstractions. Add Civitai archive, 3D project management, shared queue and explicit cross-workspace asset operations in separate increments.

Open decisions: final workspace list, whether Favourites and Downloads need independent destinations, search scope, docking constraints, keyboard alternatives and how much layout customisation to expose. Track work in [TASKS.md](../TASKS.md) and local verification in [progress.md](progress.md).
