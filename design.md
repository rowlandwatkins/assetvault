# PrismVault — Design

A native macOS digital asset manager built with Rust + [gpui-kit](https://github.com/longbridge/gpui-kit)
(GPUI, Zed's GPU UI framework). **PrismVault**. It browses image folders and encrypted `.pvlib`
vaults, renders 3D models (STL/OBJ/3MF), detects AI-generated imagery and GPS
location data, shows metadata in a right-hand panel with an offline mini-map,
and provides an AI Browser for discovering Civitai models, images and videos,
with an Activity queue for media and model-file downloads.

Polished GPUI-based native macOS photo viewer.

---

## 1. Goals & Non-goals

**Goals**

- Fast browsing of large folders (thousands of images) with a virtualized grid.
- Native macOS feel: `.app` bundle, toolbar, status bar, native file dialogs.
- Rich metadata: EXIF (incl. HEIC), PNG text, AI-generation markers, GPS location.
- 3D model previews and an interactive viewer (software renderer — no GPU mesh pipeline).
- **Encrypted vaults** (`.pvlib`): Argon2id + XChaCha20-Poly1305, compatible with
  the original `.pvlib` vault format. Vault content must never leak into
  plaintext disk caches.
- Offline operation for local folders and vaults: no network required; maps are
  rendered locally. AI Browser and downloads contact Civitai only when used.
- AI Browser discovery: Models, Images and Videos tabs with per-tab filters,
  sorts, search, galleries, generation metadata copy and settings.

**Non-goals** (for now)

- Cloud sync / sharing, editing, video playback.
- Semantic search / embeddings (modules exist from the iced implementation but are
  not wired into the UI).
- Uploading or writing downloaded Civitai media into vaults (folder downloads only).

---

## 2. Technology

| Concern | Choice |
|---|---|
| UI framework | `gpui-kit` 1.0.0 (crates.io, with `component`, `assets` and `driver` features) — GPUI entity/Render model + component library (Toolbar, StatusBar, TabBar, Button, Input, DropdownMenu, Carousel, Tooltip…) |
| Toolchain | Rust **beta** (`rust-toolchain.toml`), edition 2024 |
| Image decode | `image` crate (JPEG/PNG/WebP/BMP/TIFF), macOS `sips`/ImageIO for HEIC/HEIF/AVIF |
| EXIF / GPS | `kamadak-exif 0.5.5` (JPEG, TIFF, PNG eXIf, WebP, HEIC/HEIF via ISOBMFF) |
| Vault crypto | `argon2 0.6`, `chacha20poly1305 0.11` (XChaCha20-Poly1305), `rand 0.9`, `zeroize`, `blake3` |
| Misc | `serde`/`serde_json`, `png`, `zip` (3MF), `dirs`, `arboard` (clipboard), `notify` (unused) |
| AI Browser & downloads | `reqwest` (blocking, rustls), `tokio`, `sha2`, `tempfile`, `rustix`, `chrono`, `anyhow`, `clap`, `futures`, `indicatif`, `regex`, `rusqlite` (bundled), `url` |
| Packaging | `build-app.sh` → `target/AssetVault.app` (debug/release, Info.plist, `resources/AppIcon.icns` generated from `assets/icon.svg`) |

Build/run:

```shell
cargo build                 # debug (driver enabled) -> target/debug/assetvault
cargo test                  # unit tests
bash build-app.sh release   # -> target/AssetVault.app (~26 MB)
```

Target machine: macOS M1 Max (`192.168.1.180`), synced via `rsync`
(excluding `target`, `.git`, `.DS_Store`, `run-and-shoot.sh`), built with the
beta toolchain (`~/.rustup/toolchains/beta-aarch64-apple-darwin/bin`).

---

## 3. Module map

```
assets/
├── icon.svg            # PrismVault app icon (vault door holding a photo)
├── icon-256.png        # PNG rendering of icon.svg (About dialog; GPUI svg() is mask-only)
├── AppIcon-legacy.icns # legacy icon (kept for reference)
├── guide/*.jpg         # User Guide screenshots (embedded in the in-app guide + docs;
│                       #   Image Browser uses synthetic samples in ~/Documents/Examples,
│                       #   AI Browser shows public PG-filtered Civitai listings)
build.rs                # embeds ASSETVAULT_BUILD_HASH (env → git → .build-hash) for About
resources/
└── AppIcon.icns        # generated from assets/icon.svg (iconset → icns)
src/
├── main.rs            # App shell: PhotosApp state, Render, overlays, background jobs, helpers
├── ai_browser.rs      # AI Browser state, search controls, media download form
├── ai_browser/        # Catalogue, detail/gallery, discovery and per-tab filters
├── ai_search.rs       # Civitai requests and parsing
├── ai_search/         # Ratings, filters and catalogue models
├── civitai_download/  # Integrated folder media downloader (SQLite tracking, retries, sorting)
├── activity.rs        # Session transfer queue/history drawer
├── weights.rs         # Streaming SafeTensor downloads with SHA-256 verification
├── media/
│   ├── mod.rs         # Re-exports of modules
│   ├── scan.rs        # Directory scan (non-recursive): MediaFile { path, size, mtime, … }
│   ├── metadata.rs    # EXIF/PNG metadata lines, UserComment decode, AI detection (path/bytes)
│   ├── cache.rs       # Disk caches: dir index, EXIF, thumbs, previews, AI flag, GPS location
│   ├── thumb.rs       # 256px thumbnails + 2560px previews; sips fallback (HEIC/AVIF); 3D render
│   ├── geo.rs         # GeoPoint; GPS extraction from EXIF (kamadak-exif) + XMP fallback
│   ├── map.rs         # Offline vector map renderer (Natural Earth 1:110m land)
│   ├── land.txt       # Embedded land polygons (compact "lon,lat lon,lat …" per ring, ~57 KB)
│   ├── mesh.rs        # Mesh loaders: STL (binary/ASCII), OBJ, 3MF (ZIP + XML)
│   ├── render3d.rs    # Software rasteriser: camera, shading, jpeg/png-less RGBA output
│   ├── hdr.rs         # HEIC ISOBMFF HDR detection (not wired into UI currently)
│   └── embedding.rs   # (stub from iced port; not wired)
└── vault/             # Ported UI-agnostic .pvlib library
    ├── mod.rs         # Library API: create/unlock, add item, set_thumbnail, reader, entries, compaction
    ├── crypto.rs      # Argon2id KDF + XChaCha20-Poly1305 sealing; Keys
    ├── format.rs      # On-disk record format: header, record kinds, ItemId, AAD, commit
    ├── writer.rs      # Append-only writer (records, blobs, commit)
    ├── reader.rs      # LibraryReader: replay catalogue, read thumbnail/embedding/blob by id
    ├── catalogue.rs   # In-memory catalogue (entries, thumbnails map, embeddings)
    ├── compact.rs     # Log compaction
    └── platform.rs    # read_exact_at helper (unix/windows)
```

Test counts at the time of writing: **203 unit tests** (`cargo test`), covering
`vault::*`, `media::*`, AI Browser catalogue/filters/detail/paging/downloads,
Activity, weights and settings (3 ignored performance measurements).

---

## 4. Application state

`PhotosApp` (in `main.rs`) is the single GPUI entity; `Render` rebuilds the
element tree each frame from its fields.

### Shell / layout

| Field | Purpose |
|---|---|
| `folders: Vec<PathBuf>` | Open plain folders (left pane) |
| `current_folder: Option<usize>` | Selected folder (grid shows folder mode) |
| `vaults: Vec<VaultSlot>` | Known vaults (left pane, locked or unlocked), persisted paths |
| `current_vault: Option<usize>` | Selected vault (grid shows vault mode); **mutually exclusive** with `current_folder` |
| `files: Rc<Vec<MediaFile>>` | Filtered+sorted view backing the virtual list |
| `all_files: Vec<MediaFile>` | Unfiltered scan result of the current folder |
| `row_sizes: Rc<Vec<Size>>` | One size per grid row (virtual list indexes rows) |
| `selected: Option<usize>` | Selected folder-file index (metadata panel reads this) |
| `selected_vault_item: Option<usize>` | Selected vault item index |
| `sidebar_collapsed`, `meta_panel_open`, `meta_tab` (0 File, 1 EXIF) | Pane state (defaults: sidebar open, meta open, File tab) |
| `viewer: Option<usize>`, `carousel: Entity<CarouselState>`, `viewer_focus` | Folder full-screen viewer (carousel) |
| `vault_viewer: Option<(vault_idx, item_idx)>`, `vault_view_image`, `vault_view_error` | Vault image viewer overlay |
| `model_view: Option<ModelView>` | 3D viewer (folder item by path, or vault item `vault_item: Option<(usize, ItemId)>`) |
| `map_overlay: Option<MapOverlay>`, `map_overlay_cache` | Enlarged zoom/pan map overlay |
| `hovered_pin: Option<String>` | Which grid pin badge is hovered (expands to coordinates) |
| `vault_prompt: Option<VaultPrompt>`, `vault_password`, `vault_confirm`, `vault_focus_pending` | Vault password modal (Create/Unlock modes) |
| `drop_hover: bool` | External file drag over vault grid (blue border) |
| `search_input`, `search_query`, `sort_key`, `sort_asc` | Filter/sort controls |
| `scanning`, `scan_generation`, `processing`, `process_done`, `process_total`, `process_generation` | Background job bookkeeping (generations guard against stale results) |
| `ai_cache`, `location_cache`, `thumb_ready`, `preview_pending` | Folder-mode caches (in memory; disk caches behind them) |
| `meta_cache`, `meta_created` | Cached EXIF lines + birth time for selected folder file |
| `active_section` | Workspace: `Images` or `AiBrowser` |
| `ai_browser` | AI Browser state (tabs, query, filters, catalogue, detail/gallery, media form, ratings) |
| `activity` | Session transfer queue, history and drawer |

### Vault state

```rust
struct VaultSlot { path: PathBuf, name: String, session: Option<VaultSession> }

struct VaultSession {
    library: vault::Library,
    reader: Arc<vault::LibraryReader>,
    items: Vec<VaultItem>,                                          // id, name, size, mtime
    thumbs: HashMap<vault::ItemId, Arc<RenderImage>>,               // decoded thumbs (RAM)
    ai_flags: HashMap<vault::ItemId, bool>,                         // background scan (RAM)
    locations: HashMap<vault::ItemId, Option<GeoPoint>>,            // background scan (RAM)
    meta: Option<(vault::ItemId, Vec<String>)>,                     // EXIF lines for selected item (RAM)
}
```

**Privacy invariant**: vault-derived data (thumbnails, decoded images, EXIF lines,
AI flags, GPS locations, map images) lives only in memory or inside the encrypted
`.pvlib`. Only the vault *paths* are persisted (`~/Library/Application Support/
assetvault/vaults.json`), never passwords.

---

## 5. UI layout

```
┌─────────────────────────────────────────────────────────────────────┐
│ Toolbar: [Open ⌘O] [+ New ▾ (New Vault… ⌘N / New Folder… ⇧⌘N)]      │
├──────────┬──────────────────────────────────────────┬───────────────┤
│ Folders  │  [Search…]        [Sort: Name ↑]        │ [File][EXIF]  │
│  Pictures│ ┌─────┬─────┬─────┬─────┬─────┬─────┐    ├───────────────┤
│  ×       │ │card │card │card │card │card │card │    │ metadata rows │
│          │ │     │     │     │     │     │     │    │ (2-col table) │
│ Vaults   │ └─────┴─────┴─────┴─────┴─────┴─────┘    ├───────────────┤
│  ▣ New   │  (virtualized: 6 columns, row-indexed)   │  mini-map     │
│  ▣ test  │                                          │  + Open in    │
│          │                                          │    Maps       │
├──────────┴──────────────────────────────────────────┴───────────────┤
│ [▤ sidebar]            1463 items            [▥ meta]  [progress]   │
└─────────────────────────────────────────────────────────────────────┘
```

### Components

- **Toolbar** (`gpui-kit::Toolbar`): **Open** (FolderOpen icon, ⌘O — folder or
  `.pvlib`), **+ New** dropdown (Plus; *New Vault…* ⌘N, *New Folder…* ⇧⌘N).
- **Left pane** (160 px, width-clip animated 100 ms via `EffectTransition`):
  - *Folders*: section header (`muted_foreground`), rows with folder name + ×
    close (shown on row hover), blue accent bar on the active row.
  - *Vaults*: section header, rows with SVG padlock — closed (dark) when
    locked, open (muted) when unlocked — × on hover, active accent bar. When
    no folders/vaults exist an "Open…" hint is shown.
  - Clicking a folder switches to folder mode (clears `current_vault`);
    clicking a locked vault opens the Unlock prompt; unlocked vault selects it.
  - Empty-state page in the grid when no folders: "No folders open" + Open Folder.
- **Grid header row** (inside grid column): search `Input` with prefix icon
  (live filter by filename, ⌘F focuses it, `cleanable` × clears) + sort
  `outline` button with sort icon and dropdown caret (`DropdownMenu`: Date /
  Name / Size / File type + Reverse; natural defaults; Name asc, Date/Size
  desc; sorting composes with search; resets scroll to top). Right side shows
  status text ("Scanning folder…", "Processing N / M…", "N of M items").
- **Responsive columns**: `grid_cols` is derived from the available width
  (window width − sidebar − metadata panel − padding, divided by card size +
  gap, clamped 2..64) so the grid fills the window (and full screen). Row sizes
  are rebuilt whenever columns or card size change. Arrow keys move the
  selection (clamped per row), Enter/Space opens the selected item.
- **Grid zoom control**: small `−` / `+` pill at the bottom-right of the grid
  (folder and vault modes) steps `card_size` through `CARD_SIZES`
  (88/104/120/144/168/192/216/240 px; default 120). Changing the size rebuilds
  row sizes and re-flows the column count; buttons disable at the limits.
- **No-results / empty-folder states**: centered icon + message + Clear search
  (or Open Folder) button; loading cells show a placeholder icon until their
  thumbnail is ready; hovering a card shows a full-filename pill at the bottom
  of the grid.
- **Grid**: `v_virtual_list` over **rows** of 6 cells. Cell = 120×142
  (120 thumbnail + 22 filename strip), rounded, hover blue border, 2px blue
  border when selected. Badges:
  - AI ("AI" pill, pink-700) top-left; location pin (SVG pill) bottom-left
    (expands on hover to show 3-decimal coordinates); format badge (darkened
    colour-coded palette, white text ≥ 4.5:1 contrast: JPG/PNG/GIF/WEBP/HEIC/
    AVIF/BMP/TIFF/3D) top-right.
  - Cards always use a 2px border (no layout shift on hover): default `border`,
    hover `#2563eb66`, selected `blue` + bold filename.
  - Folder cells render the cached thumb once ready (placeholder icon while
    processing); vault cells render decrypted stored thumbs (placeholder until
    decoded).
  - Single click selects; double click opens the viewer (folder) or vault image/
    3D viewer (depending on extension).
  - Vault grid is a drop target (`on_drop::<ExternalPaths>`): external drag
    highlights border blue and encrypts dropped files into the vault.
- **Right metadata pane** (280 px, animated; default open):
  - `TabBar` segmented **File / EXIF**.
  - **File**: Name, Kind, Size, Created/Modified (folder) or Modified (vault),
    AI-generated (vault), Location + Altitude, Path/Vault. Folder
    Created/Modified from filesystem; many rows wrap. Labels muted, values
    foreground, 104px label column; values truncated at 120 chars.
  - **EXIF**: lines from `media::metadata::read_metadata_lines` (EXIF for
    JPEG/TIFF/PNG eXIf/WebP/HEIC; PNG text chunks) grouped into sections
    (Image / Camera & Lens / Exposure / Dates & Times / GPS / Comment / Text /
    Other) with humanised tag names (`humanize_label`, `exif_group`,
    `exif_entries`); cached. Double-click any row copies the value + toast.
  - **Location**: when the selected item has GPS → bottom half shows the offline
    mini-map (panel width × dynamic height, dark palette in dark mode), scale
    bar + "N ↑" overlays, coordinates, an "Offline map · Natural Earth · click
    map to enlarge" hint, and **Open in Maps** (Apple Maps URL via `open`).
    Clicking the map opens the enlarged map overlay (which has its own scale
    bar, north indicator and footer attribution).
  - Empty until an image is selected ("No file selected" / "Select an item").
- **Status bar** (`gpui-kit::StatusBar`): left sidebar toggle; centre item count;
  right metadata toggle + processing progress bar and `done/total` (monospaced).

### Overlays (rendered above the shell, mutually exclusive)

1. **Folder viewer** (`render_viewer`): dark backdrop, `Carousel` of slides
   (only selected ±1 decoded to avoid freezing on large folders), arrow keys
   ‹ / › via carousel, footer **‹ · `name · n of m` · › · Close (Esc)** + hint.
   3D: drag rotate / shift-right-drag pan / scroll zoom. Images: scroll to zoom
   (1–8×), drag to pan when zoomed, `0` resets, +/− zoom; zoomed image is
   positioned via `zoomed_image_rect`. HEIC/AVIF preview/thumb fallback.
2. **Vault image viewer** (`render_vault_image_viewer`): decrypted image decoded
   off-thread (`decode_image`, `sips_jpeg_bytes` fallback through a private 0700
   temp dir for HEIC/AVIF); footer ‹ · `name · n of m` · › · Close + hint; ←/→
   wrap (pan when zoomed), scroll to zoom, drag to pan, `0` resets; Esc/backdrop
   close; stale decode results discarded.
3. **3D viewer** (`render_vault_model` for vault items; folder 3D uses viewer
   overlay): 800 px in-memory `RenderImage`, drag rotate, shift/right-drag pan,
   scroll zoom.
4. **Map overlay** (`render_map_overlay`): 800×520 offline map; drag pan, scroll
   zoom (0.25°–120°), arrows pan, Esc/backdrop/Close; coordinates + span,
   Open in Maps.
5. **Vault password modal** (`render_vault_prompt`): Create (password + confirm)
   or Unlock (password only); masked inputs; autofocus on open; **Enter
   submits**; error banner; Argon2 runs on the background executor.
6. **User Guide** (`render_user_guide`): 13 sections with a table-of-contents
   sidebar, Previous / Next buttons, section counter and embedded screenshots;
   Esc/backdrop/Close dismiss.
7. **About** (`render_about`): icon, name, version, build hash, author.
8. **Toolbar** has a right-aligned appearance toggle (moon/sun) plus Open
   (primary) / + New; View → Appearance → Light/Dark in the menu bar (checked
   state reflects the active theme).

---

## 6. Background work & data flow

### Folder mode

```
Open / select folder
  → load_current_folder(): bg scan (scan_dir_shallow) with scan_generation
  → apply_filter(): filter (search) + sort → files/row_sizes (Rc)
  → start_processing(): chunks of 8 files × 4 workers (background_executor)
       per file: AI flag (cache→detect→save)
                 thumbnail (cache→make_thumb→save)
                 GPS location (cache→geo::location→save)
       updates ai_cache / location_cache / thumb_ready; progress N/M
  → render: reads caches only (never detection in render)
```

- Selecting an item → `ensure_meta_lines()` loads/parses EXIF lazily (cached on
  disk in `<hash>.exif.json` and in `meta_cache`).
- Viewer open → `ensure_model_view()` for 3D; `ensure_preview()` for HEIC/AVIF
  (background `make_preview` → `previews/<hash>.jpg`).
- Search/sort operate on `all_files`; `apply_filter` rebuilds `files`, dropping
  out-of-range selection.

### Vault mode

```
Create / Unlock (Open ⌘O or sidebar click)
  → password modal → Argon2id + unlock on background executor
  → VaultSession { library, reader, items }
  → kick_vault_ai_scan(): batches of 8 items, decrypt blob →
       AI flag (is_ai_generated_bytes), GPS (geo::location_from_bytes)
       → session.ai_flags / session.locations  (memory only)
  → session.meta: on selection, decrypt blob → read_metadata_lines (memory only)
  → session.thumbs: decode stored thumbnail on demand (memory only)
  → vault grid: pin/AI badges from session caches; double-click → viewer
```

- **Add Photos…** / **drop** → `add_paths_to_vault()`: background read source
  files, `make_thumb` (256px) for each, `library.add(name, mtime, bytes)` +
  `library.set_thumbnail`; rebuild `reader`, `items`, clear `thumbs`, rescan AI/GPS.
- **Remove vault ×** drops the slot; the `.pvlib` file is untouched.
- Persisted list in `~/Library/Application Support/assetvault/vaults.json` (array
  of paths; non-existent paths dropped on load).

### Native file dialogs

`cx.prompt_for_paths` / `prompt_for_new_path` (GPUI macOS `NSOpenPanel`/
`NSSavePanel` via `beginWithCompletionHandler`). After a panel returns a path we
wait 250 ms on the background executor before showing the vault password modal,
so AppKit finishes dismissing the native panel first.

---

## 7. Caches

Folder-mode disk caches under `~/Library/Caches/assetvault/`:

| File | Contents | Invalidation |
|---|---|---|
| `<hash>.dir.json` | directory index (path, size, mtime) | unused by current UI path |
| `<hash>.exif.json` | EXIF/metadata lines | mtime of source file |
| `<hash>.ai.json` | `{ "is_ai": bool }` | mtime |
| `<hash>.geo.json` | `{ "location": GeoPoint \| null }` | mtime |
| `thumbs/<hash>.jpg` | 256px JPEG thumb | mtime |
| `previews/<hash>.jpg` | 2560px JPEG preview (HEIC/AVIF) | mtime |

`hash = blake3(canonical path)`. Writes are atomic (temp + rename).

On first launch after the rename, `migrate_legacy_dirs()` moves any legacy
config/cache directories to `assetvault` if the new ones don't exist yet
(persisted vault list and cache preserved).

**Vault items never use these disk caches.** No `.ai.json`, `.geo.json`,
`.exif.json`, `thumbs/` or `previews/` entry is created for vault content; the
only temporary plaintext is the private 0700 temp dir used by `sips` (removed
immediately after conversion). Map images are cached in memory only.

---

## 8. Feature details

### AI-generated detection (`media/metadata.rs`)
- Filename markers (civitai, tensorart, midjourney, dall-e/dalle,
  stable_diffusion, novelai, comfyui, invokeai).
- Byte scan of head+tail (256 KB each) for UTF-8 and UTF-16LE markers:
  generator names (Stable Diffusion, ComfyUI, Midjourney, DALL·E, OpenAI,
  Adobe Firefly, DreamStudio, Civitai, …), IPTC `trainedAlgorithmicMedia`,
  XMP/C2PA, UserComment text, and structural markers (Negative prompt,
  CFG Scale, Steps:, Sampler:, sd-metadata, class_type, …).
- `is_ai_generated(path)` for files; `is_ai_generated_bytes(&[u8])` for vault blobs.

### GPS location (`media/geo.rs`)
- `GeoPoint { lat, lon, alt }` with `coords_text()` (5 dp), `short_text()`
  (3 dp, hover), `display_text()` (+ altitude).
- EXIF GPS: `GPSLatitude`/`GPSLatitudeRef` (N/S), `GPSLongitude`/`GPSLongitudeRef`
  (E/W) rational triplets → decimal degrees; `GPSAltitude` + `GPSAltitudeRef`.
  Rejects out-of-range values and `(0,0)`.
- **XMP fallback** when no EXIF GPS: `exif:GPSLatitude="51,30.0N"` (attribute or
  element; degrees, optional minutes/seconds, hemisphere), likewise longitude.
  Reads head+tail 512 KB.
- Supports JPEG, TIFF, PNG `eXIf`, WebP, HEIC/HEIF.

### Offline mini-map (`media/map.rs`, `media/land.txt`)
- Natural Earth 1:110 m land polygons (public domain), 128 rings / ~5 100 points,
  stored compactly (1-decimal lon,lat pairs, ~57 KB) and parsed lazily into a
  `OnceLock`.
- `MapView { center_lat, center_lon, span_deg, marker }`; `render_view()` /
  `render(point, w, h)`.
- Renders at 2× and box-downsamples: pale-blue water, soft land, graticule
  (1°/5°/10° spacing by zoom), red marker with white ring (projected, clamped
  into view). Marker lives at the projected point, not always centre.
- Fully offline; no tile servers; coordinates never leave the machine.

### 3D models (`media/mesh.rs`, `media/render3d.rs`)
- Formats: STL (binary + ASCII), OBJ (fan-triangulates polygons; expands
  vertices per unique position/normal pair so the renderer's
  `normals.len() == positions.len()` invariant holds, else computes normals),
  3MF (ZIP `3D/3dmodel.model` with manual XML scan, merges objects, unit scale).
- Software rasteriser → RGBA frame → JPEG for thumbs (256) / previews (2560) or
  in-memory `RenderImage` (800) for the interactive viewer.
- Camera distance = 3 × model radius; drag rotate, shift/right-drag pan, scroll zoom.

### HEIC/AVIF (`media/thumb.rs`)
- `image` crate cannot decode HEIC/HEIF/AVIF → `sips` fallback (ImageIO) for
  thumbnails/previews and for vault image/thumbnail bytes (`sips_jpeg_bytes`).
  Uses a per-call private (0700) temp directory deleted immediately after.

### Encrypted vault (`vault/`)
- Format: header + append-only encrypted record log with commit points
  (Argon2id-derived keys, XChaCha20-Poly1305, per-record AAD, tail hash chain),
  catalogue of entries/thumbnails/embeddings, compaction.
- Public API used by the UI: `Library::create(path, password, pad_blobs)`,
  `Library::unlock(path, password)`, `library.add(name, mtime, bytes)`,
  `library.set_thumbnail(&id, w, h, jpeg)`, `library.reader()`,
  `reader.thumbnail_bytes(&id)`, `reader.bytes(&id)`.
- UI flows: new vault (save dialog → password modal → create), unlock existing
  (Open ⌘O / click locked row → password modal → unlock), add photos, remove from
  sidebar, drag & drop files.

---

## 9. Actions & keyboard

| Action | Shortcut | Behaviour |
|---|---|---|
| `Quit` | ⌘Q (Alt+F4) | Quit |
| `CloseViewer` | Esc | Close whichever overlay is open (folder viewer, vault viewer/3D, map overlay, password modal) |
| `OpenFolder` | ⌘O (Ctrl+O) | Open dialog: folder or `.pvlib` |
| `NewVault` | ⌘N (Ctrl+N) | New Vault (save path → password modal) |
| `NewFolder` | ⇧⌘N (⇧Ctrl+N) | New Folder |
| `About` | (menu) | Open About dialog (SVG/PNG icon, version, build short hash, author) |
| `HideApp` | ⌘H | Hide PrismVault (NSApplication `hide:`) |
| `HideOthers` | ⌥⌘H | Hide other apps (`hideOtherApplications:`) |
| `ShowAll` | (menu) | Unhide all apps (`unhideAllApplications:`) |
| `ToggleSidebar` | ⌥⌘S | Collapse/expand the sidebar |
| `ToggleMetadata` | ⌥⌘I | Open/close the metadata panel |
| `FocusSearch` | ⌘F (Ctrl+F) | Focus the search box |
| `AppearanceLight` / `AppearanceDark` | View → Appearance | Switch theme |
| `ToggleAppearance` | (toolbar) | Toggle light/dark |
| grid keyboard | ← ↑ → ↓, Enter/Space | Move selection / open item |
| `MinimizeWindow` | ⌘M | Minimise the window |
| `ZoomWindow` | (menu) | Zoom the window |

The native macOS menu bar is built in `build_app_menus()` and installed with
`cx.set_menus`:

- **PrismVault**: About PrismVault, Services (system menu), Hide PrismVault,
  Hide Others, Show All, Quit PrismVault.
- **File**: Open…, New Vault…, New Folder….
- **Edit**: Undo, Redo, Cut, Copy, Paste, Delete, Select All (gpui-kit input
  actions; macOS adds Writing Tools / Dictation / Emoji automatically).
- **View**: Toggle Sidebar, Toggle Metadata Panel (macOS adds Enter Full Screen).
- **Window**: Minimize, Zoom (macOS adds Fill / Center / Move & Resize etc.).
- **Help**: PrismVault User Guide (⌘?), About PrismVault.

The **User Guide** (action `UserGuide`, Help menu / ⌘?) is a scrollable overlay
dialog with sections (`GUIDE_SECTIONS` in main.rs): heading, body text and an
embedded screenshot (`assets/guide/*.jpg`, decoded lazily into `RenderImage`s).
The same content is written up in `docs/user-guide.md`. Esc/backdrop/Close
dismisses it and returns focus to the root.

The root view tracks `focus_handle` (`track_focus`) so keybindings and menu
actions reach its `on_action` handlers; closing any overlay returns focus to
the root.

The **About dialog** is a GPUI overlay: the full-colour app icon (a 256 px PNG
rendered from `assets/icon.svg`, decoded to a `RenderImage` — GPUI's `svg()`
element only paints a single-colour alpha mask), `PrismVault`, `Version 0.1.0`,
`Build <short hash>` (from `build.rs` → `ASSETVAULT_BUILD_HASH`), `by Rowland
Watkins`, and Close (Esc).

**GPUI RenderImage colour order**: `RenderImage` expects **BGRA** bytes —
`render_image_from_rgba()` swaps red/blue when building in-memory images
(map, 3D render, decoded vault images, About icon).

Viewer-specific keys (via `viewer_focus` `on_key_down` on overlay backdrop):
←/→ step images (folder carousel, vault viewer, wrapping) or pan the map; Esc
closes. Inputs autofocus (search not automatic; password modal autofocuses).

---

## 10. Testing & verification

- **Unit tests**: `cargo test` — 203 passed, 0 failed, 3 ignored: vault
  crypto/format/catalogue/compaction, geo, map, metadata, mesh, AI catalogue and
  filters, ratings, detail/gallery navigation, Activity, weights and settings.
- **GPUI driver** (debug builds only; `GPUI_KIT_DRIVER=stdin` or
  `socket:<path>`, `GPUI_KIT_DRIVER_FOREGROUND=1` for real activation):
  commands `screenshot <path>`, `click x y` / `click label:… [count=N]`,
  `move x y`, `drag x y to x y steps=N [mods=shift]`, `scroll x y dx dy line|pixel`,
  `key <combo>`, `type <text>`, `find label:…`, `resize`, `wait`, `quit`.
  The driver keeps the app from activating unless foreground mode is set, so it
  never steals focus on the user's Mac.
- **Native dialogs cannot be driven** by the driver. For testing vault creation/
  unlock flows, a temporary env-driven source bypass is applied to the Mac
  copy, then reverted before committing. Never delete files outside `/tmp` without asking.
- On macOS `screencapture` over SSH is blocked (TCC); use driver `screenshot <path>`
  (debug builds, Metal) with an isolated `HOME` and synthetic sample data. Guide
  images are 900×600 JPEGs in `assets/guide/`.

---

## 11. Gotchas / conventions (learned the hard way)

- `h_flex()` centres children on the cross axis — use `.items_stretch()` for
  full-height panes; `img` without aspect ratio uses intrinsic size (use
  `absolute/inset_0/size_full/object_fit`).
- `.on_click` / `.on_hover` need an `.id()` first (stateful interactive element);
  `on_hover` callbacks receive `&mut App` (use `cx.entity().downgrade()` +
  `weak.update`).
- `cx.theme().muted` is a near-white **surface** token — use
  `muted_foreground` for readable secondary text; `secondary_foreground` for
  stronger text.
- `cx.background_executor().spawn(async { … }).await` for blocking work; use
  generation counters to discard stale results.
- `div().on_scroll_wheel` is deprecated in favour of `on_scroll`.
- `gpui-kit::RenderImage::new(vec![image::Frame::new(rgba)])` for in-memory
  images (3D render, map); `decode_image(bytes)` helper for RGBA bytes.
- Text fields are `Entity<InputState>`; `set_value("", window, cx)` to clear,
  `state.focus(window, cx)` to focus (needs a `&mut Window`).
- macOS native panel completion and showing our modal in the same runloop turn
  can leave the panel on screen → 250 ms settle delay before the modal.
- On this host the release `.app` is built on the Mac via `bash build-app.sh
  release` after `rsync`; the binary is ~26 MB.

---

## 12. Known limitations / future work

- App identity: bundle id `me.rowlandwatkins.prismvault.direct`, bundle/executable `PrismVault` /
  `assetvault`; legacy cache/config directories are migrated on first run.
- No folder watcher / auto-refresh (the `notify` dep is present but unwired).
- Semantic search/embeddings and HDR detection modules exist but are not in the UI.
- Mini-map detail is 1:110 m Natural Earth (coastlines/countries only; no roads or
  labels); "Open in Maps" provides full detail.
- HEIC/AVIF thumbnails/previews depend on macOS `sips` (temp file, private dir);
  in-memory ImageIO decode (objc2) would remove that window.
- Vault item EXIF/AI/GPS caches are in-memory only (recomputed on unlock).
- Vault has no item removal, password change, or export UI yet.
- No multi-select or context menus on cards/folders; keyboard grid navigation is
  supported in Image Browser. AI Browser discovery is online-only; downloaded
  media/model files go to ordinary folders, not vaults, and the Activity queue is
  session-only (no restart recovery).
- Native dialogs cannot be automated by the driver; tests are unit tests plus
  manual driver verification.


## CI

GitHub Actions builds the macOS `.app` with
[`.github/workflows/macos.yml`](../.github/workflows/macos.yml); see
[docs/ci.md](../docs/ci.md) for runner status and self-hosted setup.
