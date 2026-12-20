# AI Browser: from discovery to preservation

## Stage 1 — review build

Open **AI Browser → Models** to browse Civitai. A card represents a model, not an example image. Its cover is the first available still in provider version order; a model without a still remains selectable. The count is distinct loaded models, not the size of the provider catalogue. The width slider (160–340 px, reset 220) is independent of the Image Browser thumbnail preference.

Select a card and choose a version in the inspector. The card remains a model summary; the version ID, base, trigger words, files, sizes and reported SHA-256 values in the inspector follow the selection. Only fields supplied by the listing are available. Reported hashes are not verification or a safety guarantee.

**Download version media…** fills in the version ID, not the model or preview ID. When no valid version is listed, **Download model media…** targets the whole model instead. Review the scope, destination and limits before **Start Download**. Blank limits mean unlimited. **Browse** returns to the catalogue; leaving the form does not cancel a running job. Use **Media downloads** to return to progress and cancellation.

The folder downloader is integrated in `src/civitai_download/` (no external checkout). Its `run_with_observer` handles media retrieval, progress and cooperative cancellation. This is a **plaintext folder operation**: images/videos, metadata sidecars and a separate `assetvault/civitai-tracking.sqlite` in the configuration directory. It does not fetch model weights, archive a model or write to a vault. Do not point it at a vault as a staging area. The tracking database is not the AssetVault catalogue.

`media_artifacts` records the canonical target directory, current media path, file identity, byte length and modification time per image/quality/context. A skip requires a non-empty, matching regular file under that directory. The sorter updates its location after a successful move and only considers pairs published by this run. Historical `tracked_images` and tag summaries are separate: legacy paths alone cannot establish presence. Missing or changed files and unsupported path encodings cause a transfer attempt, never an overwrite. This is a presence check, not content authentication or a guarantee against concurrent filesystem changes. Re-download bypasses the check without deleting history.

Media success, absent provider metadata, sidecar conflicts and sidecar write errors are distinct. The final Activity message reports the latter two independently of media counts. No automatic sidecar repair or rollback of saved media.

Tag summaries retain the existing CSV columns and history scope. A database error aborts that report rather than publishing a partial query. Stage and sync once in the tag folder, then publish exclusively using the dated name and suffixes `-2` through `-1000` on conflicts. Reject linked tag folders and report failures separately from sidecars and media totals. Directory identity checks do not lock the full ancestor chain against concurrent renames.

### Verification and limits

- Synthetic catalogue tests cover duplicate listings, multiple versions and previews, missing covers, malformed IDs, version targeting and pagination link validation. A Linux GPUI smoke test switched versions 101 → 201 and inspected the prefilled form without starting a transfer.
- Folder transfers remain unverified. The folder downloader can include mature content.
- The browser rejects off-origin page links, skips unrecognised thumbnail hosts and allows only a single checked preview redirect to Civitai’s public object store. API redirects are disabled. Verify provider routes and CDN changes before widening allowances. These checks do not change the folder downloader HTTP client.

## Stage 2 — discovery review

Tab-specific provider filters and sorting replace generic searches. Requests retain scope across cursor pages. Only visible rows and a small prefetch window schedule previews. See [Civitai API capabilities](civitai-api-capabilities.md) for contracts, limits and live verification on the Mac.

## Stage 3 — model detail review

`src/ai_browser/detail.rs` keeps a single forward entry within the current catalogue generation. The grid owns a separate GPUI scroll handle. Paging appends without reordering; a fresh request scope discards the entry before replacing results. Back and Forward do not replay network searches. Model navigation is not a persistent web history.

Version previews retain the generation fields that Civitai supplies per still. If the listing only advertises `hasMeta`, opening Details requests metadata by public image ID for the selected still. Lookups are serialized and cached for up to 32 IDs in the current catalogue generation; stale responses cannot populate another still. The active image is decoded off the UI thread at up to 1600 px on the long edge, with the discovery download and source pixel caps. The filmstrip requests only the current window of thumbnails. Switching rapidly serializes large loads and checks the generation and URL before displaying a result. Missing generation data is not inferred from the model or other stills. Copy actions use the system clipboard. No generated content, prompts or history are added to settings; layout and site preferences persist.

## Stage 4 — shared gallery and Activity review

The search prefix selects a fixed HTTPS host (`civitai.red` by default or `civitai.com`). Switching site invalidates the previous generation and reloads the query. Cursor requests, model links and generation lookups use the selected host; CDN addresses still come from the provider. The integrated folder downloader retains its own `.com` endpoints. There is no automatic failover between sites.

Image results and model stills share the gallery in `src/ai_browser/detail.rs`. Images index the current result list directly, with automatic cursor paging. Gallery navigation synchronizes the selected grid item and forward entry. Copy all metadata uses the same ordered rows as the inspector, excluding transient messages. Generation lookup must finish before bulk copy is enabled.

`src/activity.rs` owns the session-only FIFO and 30-row history. It serializes media jobs using the existing observer and tracking database. Each submission captures the full reviewed configuration, not references to editable fields. The current transfer, queued jobs and outcomes remain visible across browser grids. Media progress reports files; individual model transfers report bytes. No queue state is restored after quitting.

## Shared catalogue filters

`src/ai_browser/filters.rs` renders a single scrollable panel with a fixed footer. Draft changes and the local base model search never issue catalogue requests. Apply commits a changed snapshot; Clear resets the current scope immediately. The count includes each selected value, not site, sort, query or rating. Filters are session-only. Models, Images and Videos each own an applied snapshot, including family and period. The panel, count and request builder use only the current tab’s snapshot; Reset and Clear never change another tab. Loading choices is lazy and changing site invalidates the choices cache. `src/ai_search/filters.rs` encodes the applied scope on every page. See [API capabilities](civitai-api-capabilities.md) for wire formats and limitations.

## AI Browser settings

Settings opens on the active workspace tab. The site selector and the search prefix share one preference. The Images/Videos rating mask is opt-in beyond PG and independent of the local browser and folder downloader. A scope change invalidates pending results, preview state and forward history. Reload waits until the AI catalogue is visible and Settings is dismissed, so changing preferences from Image Browser does not initiate online discovery. See [rating semantics and validation](civitai-api-capabilities.md).

## Video playback — native libmpv (review)

The [experimental playback profile](playback-build.md) omits script engines. The player still disables scripts and the on-screen controller where supported; only missing `load-scripts` and `osc` options are tolerated. Other option failures stop the player.

The Videos tab's results open in a native viewer (`src/video.rs`, `render_video_detail` in `src/ai_browser/detail.rs`). A dedicated player thread owns a libmpv handle and uses the **software render API** (`MPV_RENDER_API_TYPE_SW`) to decode into a bounded BGRA buffer (max 960 px edge, aspect preserved from `dwidth`/`dheight`). Frames are sent to the GPUI UI as ordinary `RenderImage`s over an unbounded futures channel; mpv handles audio on its own thread. No GPU/window-handle embedding or WebView is involved, so playback works the same way on macOS and Linux/X11.

Only HTTPS URLs on `civitai.com`/`civitai.red` (and their subdomains) with no credentials/port are accepted (`validate_video_url`). The player reads no user mpv config/scripts/OSD, holds the last frame at EOF, and exposes play/pause, ±5 s, a seek slider, mute/unmute and timeline display. Space toggles pause, ←/→ seek ±5 s, Esc/back stops the player. Libmpv is a runtime/build dependency (`brew install mpv` on macOS; `libmpv-dev`/`libmpv2` on Linux), and the unit test generates a tiny local Y4M clip to verify a frame renders through the native path. Playback closes when leaving the viewer/workspace; no clip is written to a vault or cache.

## Stage 5 — individual file acquisition (review)

The grid and detail inspectors share the selected version’s SafeTensor file menu. A native folder confirmation queues one immutable source, expected byte count, SHA-256 and destination. The folder media configuration, observer and tracking database are not used. `src/weights.rs` accepts only a single safe filename with a matching HTTPS site and version endpoint. It allows one checked delivery redirect, without storing signed links in history. Transfer failures report controlled messages, not URLs.

Before requesting data the worker checks for conflicts and free space with 64 MiB headroom. It hashes while streaming through a 256 KiB buffer into a private same-folder temporary file. It checks length and digest, syncs, and publishes without replacing existing files. Cancellation is cooperative between blocking operations. Normal failure drops the temporary file; abrupt termination may strand hidden `.assetvault-*.part` files. There is no byte-range resume or archive manifest yet.

## Stage 6 — portable model records (review)

`src/model_record.rs` separates a selected model version from the live catalogue. The record is a standalone UTF-8 JSON object named `civitai-<model_id>-<version_id>.assetvault.json`. Schema 1 stores `schema`, `site`, positive `model_id` and `version_id`, `title`, `creator`, `model_type`, `version`, nullable `base_model` and `description`, `triggers`, `tags`, `saved_at` (UTC RFC 3339), `permissions` and `files`. Each listed file has a name and optional format, byte count and reported SHA-256. Permission fields are nullable `no_credit`, `commercial_use` (provider terms), `derivatives` and `different_license`; missing flags remain unknown. The source link is reconstructed from site and IDs. No raw responses, API download links, preview URLs, filesystem paths, credentials or vault references are serialized.

Schema 2 adds a required `preview` object with a one-based `number`, optional `image_id`, ordered `generation` label/value pairs (up to 64), and `jpeg_base64`. A record holds one still. The name adds `-image-<ID>` or `-preview-<number>` before `.assetvault.json`. Metadata-only exports remain schema 1. Both use the same offline reader. The gallery enables preview export only for the matching loaded large frame after any metadata lookup finishes. The picker captures the current version, still and fields together. No new provider request or thumbnail fallback is used. A background worker encodes the displayed BGRA pixels as JPEG, flattening transparency against charcoal and dropping original EXIF. Offline opening uses a JPEG-only decoder with 1,600 px edge and 32 MiB allocation limits; a broken preview does not suppress readable metadata. Copy all metadata includes generation fields, not the encoded image.

The plaintext record is not authenticated. Records are limited to 2 MiB for schema 1 or 8 MiB for schema 2, 128 listed files and 2,048 tags and triggers each. Unknown versions fail closed. Writes use a synced temporary file in the destination and refuse to replace an existing record. Companion checks use only single filenames beside the record and inspect metadata without following final symlinks. Opening the record does not read, execute, fetch or hash companion contents. Copying the record and its siblings together preserves this layout. No index or vault format changes.

### Explicit local verification

`src/model_record/verify.rs` prepares a check only for a neighbouring regular file with a 64-digit hexadecimal SHA-256 and no known size mismatch. The record viewer and Activity share a queued check by identity, not filename, so reopening a record never inherits an older success. The worker opens read-only with no-follow and nonblocking flags, checks device, inode, length, modification and change times against the original snapshot, then repeats the checks on both descriptor and path after reading. This detects ordinary changes and replacements, not hostile filesystem manipulation. It streams 256 KiB blocks, honours cancellation between reads and never writes a verification marker. The result compares bytes against a user-supplied record, not an authenticated signature.

## Stage 7 — offline model library (review)

`src/model_record/library.rs` provides a local mode inside AI Browser. The File menu command enters directly without starting Discover. A dedicated input, filter, scroll handle and thumbnail map never feed online request construction. Switching into Library invalidates pending catalogue loads and retry timers. Already issued requests may finish; explicit Activity jobs continue. Switching back to Discover uses only its own editor and scope.

`src/model_record/library/index.rs` scans an explicitly chosen directory in the background. It skips dot-prefixed paths, symlinks and unrelated files, counting malformed records and unreadable entries. Scans stop at 5,000 records, 100,000 entries, depth 32 or a 32 MiB summary string budget; these are not total memory bounds. The UI reports truncation. An atomic cancellation token identifies each scan; stale scan and preview results cannot populate a replaced or closed library. Only summary fields and paths stay in the session index. No folder watcher or persistent index is used.

Filter snapshots before grouping by Civitai model and version IDs, not filenames or site aliases. Within each group show embedded previews first, then metadata-only records, newest saved first within each category. A numbered button cycles snapshots without collapsing distinct paths. Clicking opens the actual record beside its own companion files. The virtual grid loads up to four local thumbnails concurrently, with a 360 px edge; above 80 cached entries it retains the visible window. Preview decoding uses the record reader’s bounded JPEG path, not the online preview scheduler.

## Stage 8 — coordinated folder archives (review)

`src/model_record/archive/review.rs` captures one model and site at review time. A version picker resets selections. Review thumbnails reuse the existing bounded scheduler; selected stills are fetched at gallery resolution only when the queued operation runs. Generation fields (including prompts) are opt-in. Missing advertised fields can be requested by matching image ID under the PG model-preview scope. Empty metadata is allowed, but an HTTP failure aborts the job. Version metadata is mandatory, all downloads optional. Only existing validated SafeTensor sources are eligible.

`src/model_record/archive.rs` executes a single immutable Activity job. It checks for a conflicting destination and available space for selected weights, record size ceilings and a 64 MiB reserve. A private hidden folder within the library receives one schema 2 record per selected still, or one schema 1 record for a version without selected stills. Files stream sequentially via the same size and SHA-256 checks as individual downloads. Activity tracks preview count and cumulative weight bytes. No downloader tracking database, vault, sidecar or separate archive format is involved.

After all items succeed and cancellation is checked, `renameat_with(NOREPLACE)` publishes the directory `civitai-<model ID>-<version ID>` in one step. Filesystems without exclusive rename support fail rather than falling back to an overwrite. Normal errors and cancellation drop the temporary directory. This is not power-loss recovery: abrupt termination may leave hidden staging directories. Ordinary creation always refuses an existing archive. Completion rescans only the library that is still open at that destination; it never silently switches back from a different folder. Retry is a full restart.

## Stage 9 — additive archive updates (review)

The opt-in update planner requires an existing non-symlink directory with at least one readable record and no conflicting model/version identities. It skips existing preview IDs without rewriting generation data. It hashes selected existing weights against the **current listing**, not the saved record. Unrelated files are left alone. Progress includes bytes checked locally; the free-space budget excludes reused items.

New content is staged first. `archive/stage.rs` retains the staging directory handle from creation and tracks only completed files, their identities and metadata. The worker rechecks the archive directory, verified files, staged files and destination names, then publishes weights before records. It skips recursive cleanup if the staging path no longer matches its original directory. These checks do not authenticate concurrent edits to a staged file.

`fsutil/publication.rs` uses exclusive renames relative to both open directory descriptors on Linux and macOS. On Windows, it opens the canonical parent chain and both sibling directories without delete sharing during publication and uses no-replacement moves. Unavailable guards stop the update. The worker rechecks the destination after publication. A concurrent rename can leave a complete file in the original, now moved, directory. This is atomic per file, not for the whole update. Concurrent edits or interruption can leave some complete additions. Refresh and retry; an ID-less preview collision requires manual review. No cross-folder deduplication, deletion, metadata refresh or automatic repair.

## Stage 10 — local availability and storage (review)

The cancellable Library scan shares `ListedFile::local_file` with verification. For listed `.safetensors` only, it checks safe filenames, non-link regular files, positive lengths and recorded sizes when available. No digest is required for presence; no file contents are hashed or sent to Discover. Availability applies to snapshots before grouping. Selecting metadata only clears the incompatible preview constraint and vice versa.

The scanner totals logical bytes per record and separately across the scanned collection by device/inode. It discards file identities after scanning. This avoids double counting snapshots or hard links without treating equal hashes as shared storage. No duplicate deletion, allocated-space estimate or automatic refresh of external changes.

## Next stages (proposed, not implemented)

1. **Provider and navigation.** Consider deeper history and media-specific viewers. Keep local searches local.
2. **Activity and transfers.** Verify a small authorised live transfer and design interrupted-transfer recovery. Keep bulk media download distinct from preserving a selected model version.
3. **Portable archives.** Explore metadata refresh, cross-version deduplication and interrupted-job recovery. Keep schemas 1 and 2 readable. Do not silently bundle media or treat all listed files as downloaded.
4. **Shared vault destination.** A vault is storage, not another archive format. Share a single unlock session per vault. Authenticate and encrypt manifests and references to stable item IDs inside the vault. Define deletion, shared-file ownership, compaction, older-reader compatibility and recovery before modifying `.pvlib`. Test bounded-memory authenticated streaming and encrypted staging before multi-GB imports. Locking must revoke access across workspaces, cancel work, reject late completions and drop decrypted previews, indexes and membership. Never feed private vault data to the folder downloader, its database or provider search.
