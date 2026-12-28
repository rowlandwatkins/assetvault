# PrismVault

PrismVault is a **local-first photo browser for macOS, Windows, and Linux**.
Open the folders you already have, explore your photos by date, people, or
metadata, and keep private originals in encrypted `.pvlib` vaults. Face
recognition and image tagging run on your device, and the GPS map works offline.

The separate **AI Browser** is for discovering Civitai media and saving model
versions, previews, and metadata to an offline library. The Microsoft Store
version does not include it.

[Get it from the Microsoft Store](https://apps.microsoft.com/detail/9NHZ8XMTLWTT) ·
[Other downloads](https://github.com/rowlandwatkins/prismvault/releases/latest) ·
[User guide](docs/user-guide.md)

> **PrismVault was called AssetVault until 2026-12-27.** Download and program file
> names, settings folders and Linux package names still say `assetvault`, so existing
> installations keep updating and nobody loses settings.

> **Using the MCP server in 0.6.0?** It can mix up files whose names contain
> invalid characters. The fix is on `master` and will be in the next release here.

> **Upgrading from v0.5.3 or earlier?** [Install one full archive before later core
> updates](docs/update-release-note.md). For **v0.5.0–v0.5.2**, install it in a
> separate location; do not use the old app’s **Restart & Install**.

## Screenshots

The same sample library on all three platforms. Select a preview for that platform’s gallery.

| [macOS](docs/screenshots/macos.md) | [Windows](docs/screenshots/windows.md) | [Linux](docs/screenshots/linux.md) |
| --- | --- | --- |
| [![Image Browser on macOS](assets/screenshots/macos/browser.jpg)](docs/screenshots/macos.md) | [![Image Browser on Windows](assets/screenshots/windows/browser.jpg)](docs/screenshots/windows.md) | [![Image Browser on Linux](assets/screenshots/linux/browser.jpg)](docs/screenshots/linux.md) |

## Features

- [Workspace shell](docs/workspace-architecture.md) with Image Browser, AI Browser, People, Settings and Help, plus numbered Activity-rail shortcuts and collapsible Library/Sources navigation
- **Semantic tags** (local): the Inspector **Tags** tab scores the selected folder photo or unlocked vault item with **SigLIP 2** (top 5 “Search model tags” with scores) and also predicts **Danbooru tags** with **WD ViT Tagger v3** (rating, character and general tags — especially useful for Civitai JPGs with no EXIF metadata). Nothing is uploaded; vault tags stay in memory. Models are fetched with `scripts/fetch-tag-models.sh` and bundled in releases; `scripts/make-tag-labels.py` can rebuild `labels.bin` for a custom SigLIP vocabulary.
- **People** (local face recognition): YuNet detection + SFace embeddings via ONNX Runtime. Folder face data lives in a local SQLite index; unlocked vault face data is stored as encrypted embedding bundles inside `.pvlib` and loaded only in memory. Native face cards, cover crops, scan progress, click-to-edit naming, drag-and-drop/merging, right-click removal of false captures, person filter in the folder/vault grid and native face-box overlays in the viewer (toggle with B / gallery eye button; names show on hover; click a box to move/resize it and confirm a corrected position; right-click a box to rename the person or move just that face to another/new person via a scrollable list). Opt-in per folder or vault; no uploads. Vault scan progress counts saved results only. Scan again to retry unsaved photos without repeating successful scans. Manual vault face edits, including multi-photo merges, save all affected bundles in one encrypted commit. Native GPU execution providers: on macOS Auto uses CoreML (MLProgram) for the detector (SFace stays CPU); set `ASSETVAULT_FACE_BACKEND=gpu` or `ane` to run both through CoreML (GPU or CPU+Neural Engine), or `cpu` to force CPU. Windows/Linux auto-detect DirectML/OpenVINO when the loaded ONNX Runtime includes them; otherwise CPU fallback. Any native session that fails to initialize falls back to CPU automatically.
- [AI Browser](docs/user-guide.md#ai-browser--online-discovery) for Civitai models, images and videos, with per-tab filters, sort orders, search, cursor paging, preview galleries, generation metadata copy, AI Browser settings (site, ratings) and native libmpv video playback for videos
- [Archive model…](docs/user-guide.md#archive-a-model-version) to save a version, selected previews, optional generation fields and checksum-verified SafeTensors together in an unencrypted library folder. [Add missing items](docs/user-guide.md#add-to-an-existing-archive) later without replacing existing files.
- [Model Library](docs/user-guide.md#offline-model-library) (⇧⌘L) for browsing saved records in a folder and its subfolders. Search locally, filter by base model, preview or local weights, see listed SafeTensor storage and cycle snapshots of a version.
- [Offline model records](docs/user-guide.md#save-and-open-a-model-record): save version metadata as portable plaintext JSON, optionally with one gallery preview and its generation fields. Inspect it offline and verify local files against recorded SHA-256 hashes without contacting the provider.
- Media downloads and individual SafeTensor downloads via [Activity](docs/ai-browser-design.md): unencrypted folder transfers with progress, cancel, retry and SHA-256 verification for model files. Nothing is written to vaults. On macOS the Dock tile shows the active/queued Activity count as a badge. The Activity panel also has an **ML** section listing face scans and semantic/Danbooru tag jobs with running/completed/failed/cancelled status.

- Responsive **2–5-column grids** for Image Browser and AI Browser Models/Images/Videos, whose cards resize smoothly with the window and collapsed side panels (offline Model Library keeps its card size slider), with optional format badges, persistent GIF/3D
  cues, AI indicators, location pins and hover/selection states
- Grouped **Library/Sources** panel with All Items, Favorites and Hidden filters, folder/vault rows, animated collapsible sections, and native folder picker
- Image-card context menus and a live fuzzy **Command…** palette (**⌘C** in the macOS Browser context, **Ctrl+Shift+P** elsewhere), with non-destructive folder management and persistent Hide/Unhide controls; vault hides remain encrypted
- [Gallery](docs/user-guide.md#gallery) for folders and vaults with a dark canvas,
  resizable filmstrip (T) and inspector (I), immersive mode (F), native Mac
  full screen (⌃⌘F), wrap-around navigation,
  fit (0), actual pixels (1), zoom and pan
- Interactive 3D viewer for STL/OBJ/3MF (drag rotate, shift/right-drag pan,
  scroll zoom) with rendered thumbnails/previews
- Right metadata panel (File / EXIF / Tags / People tabs, copy on
  double-click, lazy EXIF cache), including caption/keyword editing and folder/vault face tools
- AI-generation detection (filename + metadata markers) with pink AI badge
- GPS location detection (EXIF + XMP fallback) with pin badge, `Location` row,
  offline vector mini-map (Natural Earth 1:110m) and a zoom/pan map overlay,
  plus "Open in Maps"
- HEIC/HEIF/AVIF thumbnails and previews on macOS (`sips`) and Windows (system codecs)
- HEIF **HDR/SDR badges** computed in the existing background scans; vault
  detection uses decrypted bytes in memory only and never writes plaintext caches
- Filename search and sorting (Date / Name / Size / File type + Reverse) in folders and [unlocked vaults](docs/search-and-indexing.md). Vault searches stay in memory.
- Drag either side panel divider to resize, double-click to reset, or use View → Restore Default Layout. Panel widths and visibility persist across launches.
- Folder and unlocked vault overview with format, size and metadata counts (Esc in the grid)
- Image Browser settings (⌘,) with optional second search/sort bar and Restore Defaults
- Shared folder/vault display preferences: thumbnail size slider, fit or crop,
  captions, extensions and independent format, AI and location indicators
- Responsive grid columns, arrow-key navigation (Enter/Space opens), ⌘F search
- Light & dark appearance (activity-rail toggle under User Guide or View → Appearance)
- Encrypted vaults (`.pvlib`): create, unlock, drag & drop, lock icons,
  in-memory metadata (AI/EXIF/3D/GPS), persisted vault list. Photo imports
  process one original at a time per vault (512 MiB per file), with progress
  and cancellation in Activity. Cancelling keeps already committed photos.
- Background folder scan + processing pipeline (AI flags, thumbnails, GPS
  locations) with progress bar; disk caches with mtime invalidation
- macOS `.app` bundle (`build-app.sh`)

## Automation and updates

- [MCP automation](docs/mcp.md) runs as a separate local stdio server with explicitly allowed folder and vault roots. It excludes hidden items, requires opt-in for edits, and has no live-GUI or HTTP bridge.
- **MCP non-UTF-8 warning and fix:** published 0.6.0 could assign the same opaque ID to distinct invalid-byte filenames, making metadata and mutations ambiguous. Do not use its MCP metadata or mutations on folders containing non-UTF-8 names. Current development now uses raw OS-level path identity and reversible display escapes (`§xNN;` on Unix, `§uNNNN;` for unpaired UTF-16 units), restoring distinct search, metadata, favorites, keywords, and hidden-state behavior. Ambiguous legacy state fails closed. No published release contains the fix. See [MCP capabilities and limits](docs/mcp-capabilities.md).
- [In-app updates](docs/updates.md) verify the signed release manifest and archive before staging a replacement alongside the current install. A core update reuses matching tag models; a full update includes them. Settings can reveal the previous installation for manual recovery. On Linux and Windows, self-updates require a dedicated portable app folder; use the package manager for package-managed installs.

## Licensing and distribution

PrismVault's own code is [MIT licensed](LICENSE). Bundled libraries, models and other assets retain separate terms. Packages include `LICENSE`, optional `SOURCE-OFFER.md` source information and an offline `THIRD_PARTY_NOTICES.txt` for icons, models, guide media, Natural Earth, ONNX Runtime, Rust dependencies and native playback components (inside `Contents/Resources` on macOS). Packaging requires Python 3. See [licensing](docs/licensing.md), [guide provenance](assets/guide/provenance/README.md) and the [current distribution review](docs/distribution-review-2026-12-23.md) for source-delivery status and outstanding redistribution questions, including qualified WebLI/Danbooru derived-model review. The SigLIP ONNX converter is now reproduced from Google's canonical checkpoint; see [export and dataset evidence](docs/siglip-onnx/README.md). **AppImage is discontinued**; supported Linux formats are the portable tarball, `.deb` and pacman package.

## Building

Requires **Rust beta** (see `rust-toolchain.toml`). All dependencies, including the
integrated Civitai folder downloader in `src/civitai_download/`, are contained in
this repository.

Build and test:

```shell
cargo build                       # debug binary: target/debug/assetvault
cargo test                        # unit tests
python3 scripts/test-mcp-client.py # independent MCP JSON-RPC client
target/debug/assetvault mcp-stdio --root /path/to/Photos # headless MCP server
bash build-app.sh release         # -> target/AssetVault.app
open target/AssetVault.app
```

An [experimental source build for playback](docs/playback-build.md) supports Linux, macOS and a [Linux-to-Windows x64 cross-build](docs/playback-windows.md). The [offline packaging rehearsal](docs/candidate-packaging.md) checks full and core candidates against local inputs. Neither experiment changes the normal builds below.

Native Civitai video playback links against **libmpv**: source builds on macOS
need `brew install mpv`, and release builds also need `dylibbundler` to copy
libmpv and its Homebrew dependencies into `AssetVault.app/Contents/Frameworks`
(the macOS release app is self-contained). Linux builds need `libmpv-dev`; the
Linux release archive needs the `libmpv2` runtime package (or full `mpv`).
Windows builds use the Rust `x86_64-pc-windows-gnu` target, MinGW, and the
shinchiro `mpv-dev` `libmpv.dll.a`; the release zip bundles `libmpv-2.dll`.

Face recognition uses **ONNX Runtime** loaded dynamically plus two OpenCV Zoo
models (YuNet MIT, SFace Apache-2.0). Fetch them for local development with
`./scripts/fetch-face-models.sh && ./scripts/fetch-ort.sh`; release builds
bundle the models in `faces/` and the runtime (`libonnxruntime.dylib`,
`onnxruntime.dll` or `libonnxruntime.so`) next to the binary / in
`Contents/Frameworks`. Models and runtime are git-ignored and SHA-256 pinned.

HEIC/HEIF/AVIF photos are supported for tagging and face scans on macOS via
ImageIO/`sips` (private temp preview) and on Windows via its own codecs, including unlocked vault items.

See [docs/semantic-tags.md](docs/semantic-tags.md) for the tag pipeline and the
decision to keep derived tag results session-only (not persisted in folders or
vaults).

Semantic image tags use **SigLIP 2** (`vision_model_fp16.onnx`, Apache-2.0) and
a committed `assets/tags/labels.bin` vocabulary; Danbooru tags use **WD ViT
Tagger v3** (`wd-vit-tagger-v3.onnx`, Apache-2.0) with the committed
`danbooru_tags.csv`. Fetch the models with `./scripts/fetch-tag-models.sh`;
release builds bundle them under `tags/`. Regenerate `labels.bin` for a custom
vocabulary with `scripts/make-tag-labels.py` (see `assets/tags/README.md`).

Prebuilt releases are attached to GitHub Releases: Apple silicon macOS
(`AssetVault-<version>-macOS-arm64.dmg`, macOS 15 or later; drag the app to
Applications), Windows x86-64 (`AssetVault-<version>-windows-x86_64.zip`, with
`libmpv-2.dll` bundled) and Linux x86-64 (`AssetVault-<version>-linux-x86_64.tar.gz`,
plus `.deb` and `.pkg.tar.zst` pacman packages), each with a SHA-256 checksum.
The Linux builds need X11/XWayland and Vulkan; all supported Linux packages use
the system libmpv runtime. **AppImage is discontinued**; existing AppImage users
should migrate to a supported Linux package manually. AUR is not part of the
release process; see [docs/packaging.md](docs/packaging.md) for the supported
Linux formats.

Development driving (debug builds only):

```shell
GPUI_KIT_DRIVER=stdin ./target/debug/assetvault
```

## Architecture

```
src/
├── main.rs          # App shell: PhotosApp state, Render, overlays, background jobs
├── ai_browser.rs    # AI Browser state, tabs, downloads and search controls
├── ai_browser/      # Catalogue, gallery, discovery and per-tab filter UI
├── ai_search.rs     # Civitai API requests and result parsing
├── ai_search/       # Ratings, filters and catalogue models
├── civitai_download/# Integrated Civitai media downloader (destination-aware tracking, sidecar reporting, sorting)
├── activity.rs      # Session transfer queue and history
├── weights.rs       # Streaming model downloads and SHA-256 checks
├── model_record.rs  # Versioned offline model records and companion file status
├── model_record/    # Library, previews, coordinated archives and file verification
├── media/
│   ├── scan.rs      # Non-recursive folder scan
│   ├── metadata.rs  # EXIF/PNG metadata, UserComment decode, AI detection
│   ├── cache.rs     # Disk caches (EXIF, thumbnails, previews, AI flags, GPS)
│   ├── thumb.rs     # Thumbnails/previews; sips/WIC fallback for HEIC/AVIF; 3D render
│   ├── geo.rs       # GPS extraction (EXIF + XMP fallback)
│   ├── map.rs       # Offline vector map renderer (+ land.txt Natural Earth data)
│   ├── mesh.rs      # 3D mesh parsing (STL/OBJ/3MF)
│   ├── render3d.rs  # Software 3D renderer
│   └── hdr.rs       # HEIF HDR/SDR detection for folder and vault badges
└── vault/           # Encrypted .pvlib library (Argon2id + XChaCha20-Poly1305)
```

See [design.md](design.md) for the core design, [docs/ai-browser-design.md](docs/ai-browser-design.md)
and [docs/civitai-api-capabilities.md](docs/civitai-api-capabilities.md) for the
AI Browser and Civitai integration, and [TASKS.md](TASKS.md) for the task list.
