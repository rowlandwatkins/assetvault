# Media search and indexing

## Folder metadata cache

On launch, PrismVault still enumerates the open folder to find new, removed, or changed files. On a warm launch in the default name-sorted **All Items** view, it starts validating and decoding up to 12 cached thumbnails before opening the window, without waiting for the full listing. These cards are a noninteractive preview until the scan completes. PrismVault checks folder access, each file's size and modification time, current hidden-item settings, and thumbnail freshness. Missing, changed, or symlinked preview entries are not shown. A first visit or cleared cache still needs the ordinary folder scan. Saved vault shortcuts remain visible but locked when their storage is offline; PrismVault does not check their volumes on the startup path.

### Measuring first images

The [macOS startup benchmark](../scripts/benchmark-folder-startup.py) uses
Pillow, a scratch `HOME` and synthetic JPEGs. It times a fresh process through
the first GPUI screenshot containing actual thumbnail pixels (including capture
and PNG output overhead). An internal optimized build with the offscreen driver
is suitable for comparison. Never distribute a driver-enabled release binary.

```sh
cargo build --release --locked --bin assetvault --features gpui-kit/driver-in-release
python3 scripts/benchmark-folder-startup.py target/release/assetvault --files 50000 --runs 5
```

On an M1 Max with a warm cache, five launches showed a first thumbnail in
**0.40–0.44 s** with 1,200 images, and **0.40–0.41 s** with 50,000 images. The
50,000-image cold warmup took **5.30 s**. These results are for local synthetic
files and do not establish the timing of large user libraries, network volumes,
cloud-backed files, or a first launch without a snapshot.

The folder listing does not wait for first-seen timestamps or the People index. On that path, PrismVault checks cached thumbnails for the first 32 cards in display order before planning the rest. Cache checks and the initial folder People lookup run off the UI thread. Only files with missing or stale results appear in the **Media metadata** task; a cache-only pass does not show a processing bar.

HEIC and HEIF HDR results are cached for folders, including an unknown result when a readable file has no usable HDR data. The cache compares the source modification time and file size, not when the cache was written. Existing HEIC/HEIF files need one pass to populate the new cache. EXIF display and capture-date lookups reuse cached results even when a readable file has no metadata. Filesystem read failures in HDR and EXIF can be retried. Vault metadata still stays in the unlocked session; it is not sent to the folder cache.

## In-memory catalogue search

Unlocking already makes filenames, original modification times, sizes and stable item IDs available to the app. `src/vault_search.rs` uses that catalogue, not a new database. There is no format migration. A locked slot has no searchable session.

Each unlock creates its own search editor and `VaultView`. Switching sources retains the query **while the vault remains open**. Closing the vault drops the session, its result list and its editor, including undo history. Reopening starts with an empty query and name ascending. The app does not save queries to settings, indexes, logs or remote services. This is not a guarantee of secure memory erasure or protection from OS swap, screenshots, clipboard contents or input methods.

## Result identity and scope

- Lowercase filenames once at catalogue load. Trim and lowercase the query; match a literal substring including extensions. No wildcard, token syntax or global search. A query change scans the sorted positions, not the image bytes.
- Name, original modification date, file size and extension are catalogue fields or derived from them. Sort only on catalogue or sort-key changes; reverse the ordered positions for reverse order. Break ties by lowercase name and ID.
- The grid, selection, inspector, keyboard navigation, gallery and filmstrip resolve positions through the same visible list. Follow selection by ID, not filename or old position. Clear selection if the ID is no longer visible. Reapply the current search and sort on import. Resolve pending imports against the original session, not a reusable sidebar slot.
- The overview and AI/GPS background scan always use the whole catalogue. Existing thumbnail, inspection and preview work can decrypt content; the search operation itself does not need to decrypt originals. No decrypted vault thumbnail or search index is sent to the folder cache.

## Future metadata search (not implemented)

Before indexing EXIF, tags, prompts or embeddings, define a versioned, authenticated representation inside the vault and account for import, removal, compaction and older readers. Avoid external plaintext indexes. Make backfill interruptible, report coverage, cancel on close, and reject stale results by session and item ID. No background work should unlock a vault or send a query to an online workspace.

## Verification

Linux GPUI check with a disposable four-image encrypted vault: unlock, Ctrl+F, query matching two items, reverse order, open both via gallery, search for a non-match and clear. The overview still showed four items. SHA-256 of the vault was unchanged; neither test query was found in isolated configuration or cache directories. Unit tests cover duplicate names, case handling, import, ordering and independent views. For Mac regression checks, use ⌘F immediately after unlocking, test both toolbar placements, switch between two vaults and a folder, then close and reopen a vault. Confirm each open source retains its own query and that reopening starts with an empty field.
