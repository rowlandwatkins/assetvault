# AI Browser: from discovery to preservation

## Stage 1 — review build

Open **AI Browser → Models** to browse Civitai. A card represents a model, not an example image. Its cover is the first available still in provider version order; a model without a still remains selectable. The count is distinct loaded models, not the size of the provider catalogue. The width slider (160–340 px, reset 220) is independent of the Image Browser thumbnail preference.

Select a card and choose a version in the inspector. The card remains a model summary; the version ID, base, trigger words, files, sizes and reported SHA-256 values in the inspector follow the selection. Only fields supplied by the listing are available. Reported hashes are not verification or a safety guarantee.

**Download version media…** fills in the version ID, not the model or preview ID. When no valid version is listed, **Download model media…** targets the whole model instead. Review the scope, destination and limits before **Start Download**. Blank limits mean unlimited. **Browse** returns to the catalogue; leaving the form does not cancel a running job. Use **Media downloads** to return to progress and cancellation.

The folder downloader is integrated in `src/civitai_download/` (no external checkout). Its `run_with_observer` handles media retrieval, progress and cooperative cancellation. This is a **plaintext folder operation**: images/videos, metadata sidecars and a separate `assetvault/civitai-tracking.sqlite` in the configuration directory. It does not fetch model weights, archive a model or write to a vault. Do not point it at a vault as a staging area. The tracking database is not the AssetVault catalogue.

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

## Stage 5 — individual file acquisition (review)

The grid and detail inspectors share the selected version’s SafeTensor file menu. A native folder confirmation queues one immutable source, expected byte count, SHA-256 and destination. The folder media configuration, observer and tracking database are not used. `src/weights.rs` accepts only a single safe filename with a matching HTTPS site and version endpoint. It allows one checked delivery redirect, without storing signed links in history. Transfer failures report controlled messages, not URLs.

Before requesting data the worker checks for conflicts and free space with 64 MiB headroom. It hashes while streaming through a 256 KiB buffer into a private same-folder temporary file. It checks length and digest, syncs, and publishes without replacing existing files. Cancellation is cooperative between blocking operations. Normal failure drops the temporary file; abrupt termination may strand hidden `.assetvault-*.part` files. There is no byte-range resume or archive manifest yet.

## Next stages (proposed, not implemented)

1. **Provider and navigation.** Consider deeper history and media-specific viewers. Keep local searches local.
2. **Activity and transfers.** Verify a small authorised live transfer and design interrupted-transfer recovery. Keep bulk media download distinct from preserving a selected model version.
3. **Portable archives.** An archive operation preserves a logical asset. A versioned manifest records provider IDs, attribution, licence, source URLs without credentials, versions and relationships to selected files and previews. First exercise offline reads, missing files, duplicates, updates and interrupted writes with a documented folder layout.
4. **Shared vault destination.** A vault is storage, not another archive format. Share a single unlock session per vault. Authenticate and encrypt manifests and references to stable item IDs inside the vault. Define deletion, shared-file ownership, compaction, older-reader compatibility and recovery before modifying `.pvlib`. Test bounded-memory authenticated streaming and encrypted staging before multi-GB imports. Locking must revoke access across workspaces, cancel work, reject late completions and drop decrypted previews, indexes and membership. Never feed private vault data to the folder downloader, its database or provider search.
