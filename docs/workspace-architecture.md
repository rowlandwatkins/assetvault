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

- `src/shell.rs` composes the rail and one workspace. On macOS the rail is 80 points wide and extends behind the native traffic lights. A transparent title bar lets the right divider reach the top edge. A separate 51-point application title bar contains the activity toggle and draggable title. The global light/dark appearance toggle sits at the bottom of the activity rail, under User Guide. The workspace toolbar sits below it: GPUI Toolbar consumes mouse presses even on empty areas and must not wrap the drag region. When the rail is hidden, keep its native button inset only on the title row. Other platforms keep a 52-pixel rail and system title bar. Minimum window width reserves 428 logical pixels for workspace content in either layout. The active Images icon has a rounded highlight. Clicking it or pressing ⌘1 opens Image Browser; when already active, it toggles the source list, not the current folder, vault session or selection. In the Browser context, ⌘2 opens AI Browser, ⌘3 People, ⌘4 Settings, ⌘5 User Guide and ⌘6 toggles appearance. Gallery keeps its number-key zoom controls. The existing View → Toggle Sidebar command and ⌥⌘S remain. Settings, User Guide and the appearance toggle sit at the bottom with tooltips and accessible names. Modal dialogs cover the active view.
- `src/source_tree.rs` owns app-controlled section headers and one child `TreeState` per section. Headers are left-justified with right-aligned disclosure arrows visible only on hover. Header clicks and ←/→ drive 180 ms height/opacity transitions without competing with Tree’s built-in root toggle. Each section has a dedicated focus handle, and selection is restored by stable ID after folder, vault, filter, and workspace changes. A shared app-owned `TransitionState<f32>` animates the visible source count so additions grow and removals shrink rows and container height together; outgoing rows remain mounted briefly with stale-timer cancellation and Reduced Motion support. Explicit open/add actions leave Gallery or other workspaces, cancel temporary inspector displacement, set `collapsed = false`, expand SOURCES, save preferences, and rebuild the affected Trees; startup alone does not override a collapsed preference. DATES, PEOPLE and PLACES are empty collapsible placeholders for later categorisation. The bottom icon-only **+** menu remains outside the Trees; **New Source…** retains the existing-directory picker, while Chapter/Person/Group/Location items are disabled placeholders. Opposite the button, a circular percentage indicator follows the selected source’s folder-processing or vault-import counts and hides when idle or outside Image Browser. When no folders or vaults are open, no placeholder children are emitted under SOURCES; the main empty state uses Add a Source to Get Started and Open Source, while an existing empty folder retains This folder has no images and Open Folder.
- `src/gallery.rs` is a view of Image Browser, not a second workspace. It replaces the rail and grid, retaining the Mac title bar outside immersive mode. It uses the current folder results or vault order, renders one active item and a viewport-sized range of cached thumbnails, and reuses the File/EXIF inspector. The strip and inspector persist visibility and dimensions separately from the browser. `src/panels.rs` shares GPUI resize handles, with a vertical axis for the filmstrip. Animate the visible fraction of each panel, not the pointer position or saved size. The canvas uses the same sampled dimensions for pan and zoom. Immersive mode is temporary and independent of native full screen. Returning reveals the current selection in the grid. In this context ⌘1 means actual pixels rather than Sources. Vault thumbnails stay in memory; the gallery does not create a second disk cache.
- The workspace keeps its toolbar, optional second search/sort row, sources, grid, inspector and status bar. The activity button replaces the redundant status-bar source toggle. At narrow widths give sources priority over the inspector; explicitly opening the inspector can collapse sources. Calculate grid columns and inspector position from the remaining width, not the full window. Constrain the rendered thumbnail width when necessary without changing its saved size.
- GPUI Kit’s default component assets lack some icons. Load the bundled Lucide catalog to keep Images, Help and Display Options visible. No remote icon loading is needed.
- Settings → Image Browser and the display menu share a single preference model. User feedback confirmed the search width, continuous resizing, live size label, one-click 120 px reset and persistence. Default to square crops, all caption/indicator switches on and a single toolbar. Keep **Put search and sort on a second bar** optional. Folder and vault controls share layout but not editor state. [Vault search](search-and-indexing.md) uses a session-local view of the unlocked catalogue. Don’t overwrite preferences saved by earlier builds.

### Proposed interactions as workspaces arrive

- An inactive workspace button selects that workspace; clicking the active one toggles its sources. Use stable action IDs, accessible labels, shortcut hints and a visible selection cue. Keep Settings and Help fixed; consider hiding/reordering workspace buttons and a queue count badge later.
- Numbered macOS navigation now follows the real Activity rail: ⌘1 Images, ⌘2 AI Browser, ⌘3 People, ⌘4 Settings, ⌘5 User Guide and ⌘6 appearance. Only bind shortcuts to real features. Favourites may be a collection rather than its own workspace. Activity is already a bottom drawer.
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

### Vault compaction (storage API only)

Compaction holds the append lock through publication. It compares the on-disk commit with the shared cursor and replays the committed catalogue before rewriting. If a worker committed an import, thumbnail or embedding that the foreground has not applied, compaction refuses rather than omitting it. Apply pending changes or reopen and retry. Replay reads metadata and bulk record tags, not all originals, but adds work and temporarily retains a second catalogue. Successful replacement invalidates old writers; existing readers remain snapshots. Any future UI integration must refresh readers and background owners after success.

`src/vault/compaction_stage.rs` checks the leased file and private staging identities. Linux and macOS exchange names relative to open directory handles and check the displaced file before cleanup. Unsupported exchange fails rather than falling back to overwrite. Windows moves the original to `previous.pvlib` in the adjacent `.assetvault-compact-*` directory, then installs without replacement. A failed install attempts restoration without overwrite. **This is not atomic on Windows**: interruption can leave the original in that directory. Preserve all copies, quit writers and inspect them before manually restoring to an unused path. Never recursively delete an abandoned compaction directory. On Unix, an interrupted exchange can leave the old vault under `replacement`.

These checks address cooperating writers and accidental file moves, not arbitrary simultaneous filesystem manipulation, cloud sync conflicts or guaranteed recovery after power loss. The operation remains unavailable in the UI.

## AI Browser modes

Discover and Library share one activity-bar workspace and a model card width preference. Discover owns the online catalogue and Civitai scope. Library owns a session-only folder scan, local query, grouped version cards, scroll position and in-memory thumbnails. File → Model Library (⇧⌘L) enters directly without requesting the catalogue. The record viewer is shared with Image Browser → Open. Switching modes is not a transfer cancellation or vault lock. See [AI Browser design](ai-browser-design.md).

## Playback and vault scan ownership

Each libmpv worker publishes to a single pending snapshot (`src/video/mailbox.rs`). A capacity-one wakeup carries no pixels. New frames replace pending frames; status-only updates keep the pending frame, latest playback state and any unread error. Delivery never waits for GPUI to consume a frame, so shutdown can join the worker. GPUI still checks the player ID. This bounds queued frames, not decoder or renderer memory.

Vault face scans check the scan generation and unlocked reader identity before applying each chunk. `VaultFaceIndex::commit_scan` stages only affected clusters, writes one encrypted bundle (including empty detections), then publishes the cluster changes and scanned flag. `src/people/scan_progress.rs` counts saved items, not attempted inputs. Analysis failures leave individual items eligible for retry; persistence failure stops the batch. Scanning commits one photo at a time.

Manual People and Gallery edits use `VaultFaceIndex::commit_edit` (`src/faces/vault/edit.rs`). A temporary index shares unmodified photo bundles with the live index. The vault validates every affected item and appends all changed bundles as one existing `.pvlib` commit group. Only then are the catalogue offsets, shared reader map and live face index updated. An empty bundle preserves the scanned marker after a last-face removal. Gallery corrections check both the pending request and the active reader before applying a background result.

Face writes still run on the foreground thread. Large merges can allocate a draft cluster map and encoded bundles for all affected photos; measure peak memory and UI latency before moving this path into a worker. Grouped edits use the existing commit mechanism, not a new recovery protocol for interrupted header writes.

## Shared Activity panel

The bottom Activity drawer is distinct from the vertical activity bar. Both browser status bars and the media download form control the same session queue. It starts closed; a submitted job opens it. Its GPUI divider stores the desired height independently of viewport clamping. Double-click and Restore Default Layout reset the height. Galleries omit the drawer while jobs continue. Confirming an individual model file from detail returns to the grid so the shared drawer is visible. Media downloads, model downloads, coordinated version archives and local checksum verification use the same serial queue. Successful archives trigger a rescan only if the destination library is still open. A record shows verification status and cancellation inline while open; closing it leaves the job running in Activity. See [AI Browser stages 4–8](ai-browser-design.md) for transfer and verification semantics.

**Local tasks** share the drawer but not the serial downloader queue. Vault imports have one pending path queue per unlocked session, keyed by its editor entity rather than a sidebar position. `src/vault_import.rs` schedules one file at a time, updates the foreground catalogue only after a successful commit and refreshes the visible grid on the first item, periodically (500 ms) and at completion. Additional drops join that session’s import. Closing a session or pressing Cancel stops pending work; an append that has already begun can finish. Activity retains anonymous counts, not decrypted names or paths.

`src/vault/import.rs` uses the existing vault append lock, epoch and record types. The original and optional thumbnail share one commit. The reader learns the new offsets without replacing its identity, so active readers can continue. A content-hash set skips duplicates within and across batches. Original bytes, encryption buffers and decoded pixels are still whole-file allocations; the 512 MiB input limit applies per file, not to aggregate process memory. This path is not intended for multi-gigabyte model weights.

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
