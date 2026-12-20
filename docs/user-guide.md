# AssetVault — User Guide

AssetVault is a native macOS digital asset manager for image folders, 3D
models and encrypted `.pvlib` vaults, with metadata, AI-generation detection,
GPS location and offline maps, plus an AI Browser and download Activity for
Civitai. This guide covers the current feature set.

> The same guide is available inside the app: **Help → AssetVault User Guide**
> (or ⌘?). The Image Browser screenshots use a set of 20 synthetic sample files
> in `~/Documents/Examples` and a synthetic demo vault (no personal data); the
> AI Browser screenshots show public Civitai listings with the default PG
> filter.

![The in-app User Guide](../assets/guide/13-user-guide.jpg)

## Overview

![AssetVault main window](../assets/guide/01-overview.jpg)

- **Activity bar** (far left) — on macOS the native window buttons sit above the workspace icons. Drag the AssetVault title or empty space on the top row to move the window. Click the icon beside the window buttons or choose **View → Toggle Activity Bar** (⌥⌘A, Ctrl+Alt+A on Linux). This hides just the vertical icon strip and is remembered across launches. Click the highlighted Image Browser icon to show or hide the source list (⌘1 on Mac, Ctrl+1 on Linux), or the sparkles icon to open **AI Browser**. Settings and User Guide stay at the bottom. On narrow windows, opening the inspector can collapse the source list; use the Image Browser icon to bring it back.
- **Toolbar** — **Open** (⌘O) opens a folder, a `.pvlib` vault or a model record; **+ New**
  creates a new vault (⌘N) or folder (⇧⌘N).
- **Left pane** — *Folders* and *Vaults* lists. Click a folder or unlocked vault
  to show it in the grid; click a locked vault to unlock it. Close a row with
  × (vault files are left on disk). Toggle the pane with the Image Browser icon
  or **View → Toggle Sidebar** (⌥⌘S).
- **Search and sort** share the main toolbar by default. They apply only to the current folder or unlocked vault.
- **Grid** — virtualized thumbnails whose column count adapts to the window
  width (including full screen and compacted side panels, so the grid always
  fills the available space). Drag the status-bar slider to resize thumbnails
  (88–240 px), or use **− / +** for 16 px steps. Click the pixel value beside **+**
  to reset to 120 px. Folders and vaults share the size. Single-click selects
  an item (blue ring + bold filename, metadata updates); double-click opens it.
  Hovering a card shows its full name in a pill at the bottom of the grid and
  expands the pin badge. Arrow keys move the selection and **Enter** / **Space**
  opens the selected item.
- **Metadata pane** (right, default open) — **File** and **EXIF** tabs, plus a
  location mini-map when the selected item has GPS data. Toggle with
  the **properties collapse icon** at the far right of the Mac title bar
  (or top toolbar),
  **View → Toggle Metadata Panel** (⌥⌘I), or the divider handle.
- **Status bar** — thumbnail size, item count and the
  folder scan status. Processing progress (`done/total` and percentage) appears
  here only for jobs lasting longer than 400 ms and disappears on completion.

## Folder and vault overview

With nothing selected, the inspector shows the entire folder or unlocked vault without tabs, even during a search. It lists item count, total file size (not encrypted storage overhead), formats by frequency, geotagged items and AI indicators. Metadata counts are partial while scanning. Select a thumbnail to slide the **File / EXIF** tabs into view. Switching items keeps the tabs in place. Press **Esc** in the grid to slide them away and return to the overview. The next selection restores the last tab you used. Esc in the viewer closes the viewer first.

Folder thumbnails may regenerate once to honour EXIF orientation. Original files are not changed. Older thumbnails embedded in vaults are not rewritten.

## Resize and restore the layout

Drag the right edge of Sources or the left edge of the inspector, above or below the toggle arrow. Double-click a divider to restore just that width (160 px for Sources, 300 px for the inspector). The browser remembers widths and explicit visibility choices across restarts. A narrow window may temporarily reduce the widths or hide the inspector to protect the grid.

**View → Restore Default Layout** or **Settings → Layout → Restore Default Layout** reopens both side panels at their default widths and returns search and sort to the main toolbar. It leaves thumbnail size and badges alone. **Restore Defaults** resets all Image Browser preferences, including the layout.

## Image Browser settings and grid badges

Open **AssetVault → Settings…** (⌘, on Mac, Ctrl+, on Linux) or choose **Settings…** from the toolbar’s sliders icon. Enable **Put search and sort on a second bar** to try a separate row without changing the current query or sort. Changes save immediately. Close with **Done** or Escape.

**Restore Defaults** sets thumbnails to 120 px, turns on filenames, extensions, format badges, AI and location indicators, turns off uncropped fitting and returns search to the main toolbar. Earlier saved choices are preserved until you change or reset them.

For quick changes click the **Display Options** sliders icon. Toggle filenames, file extensions, extra format badges, AI indicators and location indicators independently. GIF and 3D badges remain visible. **Fit thumbnails without cropping** shows the entire thumbnail inside its square. Hover still reveals the full filename; hiding badges does not turn off metadata processing.

The app remembers these settings and thumbnail size across launches in `assetvault/display.json` under the system configuration directory. The file contains only display settings, not names, paths or vault content.

| Badge | Position | Meaning |
|---|---|---|
| **AI** (pink) | top-left | Filename or embedded metadata matches an AI indicator; this does not prove origin |
| **Location pin** | bottom-left | Image has GPS coordinates (hover the card to expand the badge with coordinates) |
| **Format** (colour-coded) | top-right | JPG, PNG, GIF, WEBP, HEIC, AVIF, BMP, TIFF, **3D** |

Thumbnails are generated in the background (4 workers, disk-cached) along with
AI detection and GPS extraction; the progress bar in the status bar shows
progress.

## Searching and sorting

![Search](../assets/guide/03-search.jpg)

Press **⌘F** or click the search box to filter the current folder or unlocked
vault by filename. Matching ignores case and includes the extension (try `.jpg`).
The status bar shows `N of M items`. Clear with × or, when nothing matches,
**Clear search**. Gallery arrows and the filmstrip follow only matching items.

Each unlocked vault keeps its own search and sort while you switch sources.
Switching away does **not** lock the vault. Close its sidebar row with × to
discard the session. Reopening requires the password and starts unfiltered.
There is no saved search history or separate vault index. See [search and indexing](search-and-indexing.md).

![Sort menu](../assets/guide/02-sort.jpg)

Click the sort button (e.g. **Name ↑**) to choose **Date**, **Name**, **Size**
or **File type**, and **Reverse order**. Defaults: Name/Type ascending,
Date/Size descending (newest/largest first).
## People — local face recognition

Click the **People** icon in the activity rail (between AI Browser and Settings) to open the native People workspace for the current folder or unlocked vault. It runs entirely on this computer: YuNet detects faces with five landmarks and SFace creates 128-dimensional embeddings via ONNX Runtime on the CPU. Nothing is uploaded.

Choose **Scan faces** to index the current folder or unlocked vault (JPEG, PNG, WebP, BMP, TIFF, GIF, HEIC, HEIF and AVIF; HEIC/HEIF/AVIF use macOS ImageIO on Mac). Progress shows the number of photos and faces found; unchanged folder files are skipped on later scans, and already-scanned vault items are skipped. Each detected face is grouped into a suggested cluster (person). Clusters appear as native face cards with a representative crop, name and photo/face counts.

- Folder face data lives in the local SQLite index (`faces.sqlite` in the app data directory). Vault face boxes, embeddings, cover crops and names are stored encrypted inside `.pvlib` as face embedding bundles; they are loaded only in memory while the vault is unlocked and never written to the plaintext SQLite index. Renaming or merging in a vault rewrites the affected encrypted bundles.
- Clicking a person card in a vault filters the unlocked vault grid to that person's items; the same filter chip clears it. Locked vaults show no face data.

- Click a person card to switch back to the Image Browser filtered to that person's photos in the current folder. A **Person: Name** chip beside the search box clears the filter.
- **Drag a person card onto another card** and drop it to merge the two clusters into one person: the target card keeps its name (or adopts the dragged card's name if the target is unnamed). The target card highlights while a compatible card is dragged over it; dragging a card onto itself is ignored. This works for both folders and unlocked vaults (vault bundles are rewritten encrypted).
- **Click the person's name** (or **Unnamed person**) on a card to edit it inline: type a name, then press Enter or click **Save**; **Cancel** or Esc leaves it unchanged. The pencil icon and "click the name to edit" hint mark the editable field. Names and merges stay in the local face index (`faces.sqlite` in the app data directory) or encrypted vault bundles.
- Click the **…** button on a person card to rename the cluster or merge it into another person cluster from a menu as well.
- **Right-click a person card** to remove a false detection: **Remove this face capture** removes the cover face shown on the card (the person disappears when no faces remain), and for multi-face clusters **Remove all N faces in this person** removes the whole person from People. Original photos and vault items are untouched; folder scans skip unchanged files and vault scans skip scanned items, so removed false positives stay removed until the image changes or is rescanned.
- In the Gallery, detected faces are outlined with native GPUI boxes and names appear on hover. Toggle face boxes on/off with **B**, the eye button in the gallery bar, or **Settings → Image Browser → Show face boxes in the gallery**. Zoom and pan keep the boxes aligned with the image.
- **Correct a face position:** click a face box to enter edit mode; drag the box to move it, or drag its corner handles to resize; then click **Confirm position** (or **Cancel** / Esc). AssetVault re-detects and re-embeds the face inside the chosen rectangle, updates the folder SQLite index or encrypted vault face bundle, and re-clusters it while carrying over the old name if the previous cluster had only that face. A standard landmark fallback is used if the detector misses an atypical/profile face.
- **Correct a face label:** right-click a face box and choose **Rename person…** to rename that person cluster (the existing rename/merge dialog opens, with other people in a scrollable dropdown list to merge into), or **Move face to another person…** to move only that face to an existing person from a scrollable list or a new unnamed person. The rectangle's label updates immediately and the folder SQLite index or encrypted vault face bundle is rewritten.
- Scanning is opt-in per folder/vault. The CPU backend works everywhere. On macOS the Auto backend uses CoreML (MLProgram) for YuNet detection while keeping the tiny SFace embedder on CPU (measured faster); set `ASSETVAULT_FACE_BACKEND=gpu` for CoreML on both or `ane` for Core ML CPU + Neural Engine, or `cpu` to force CPU. Native sessions fall back to CPU if they cannot initialize. Windows DirectML and Linux OpenVINO are detected when the bundled/loaded ONNX Runtime includes them; the current Windows/Linux bundles ship the CPU runtime, so they run CPU until an EP-enabled runtime is bundled.
- **Settings → Image Browser → Face recognition** shows the current `ASSETVAULT_FACE_BACKEND` value, requested mode, effective Detector and Embedder backends, and the loaded ONNX Runtime library. The environment variable is read at startup, so restart AssetVault after changing it.


## AI Browser — online discovery

![AI Browser — Models](../assets/guide/15-ai-models.jpg)

Select **AI Browser → Discover** to contact Civitai. To browse offline without starting Discover, use **File → Model Library** (⇧⌘L). The Models, Images and Videos tabs in Discover browse each feed. The dropdown inside the search box chooses **civitai.red** (default) or **civitai.com**. The app remembers your choice. Switching sites sends the current search to the new site and starts a fresh results list. Unlike folder and vault search, this sends the text you enter to the provider. Choose the search field before typing:

- **Models:** model text, tag or creator username.
- **Images / Videos:** uploader username (letters, digits and underscores). This is not a prompt search. Choose base models in **Filters**, not in the search box.

![AI Browser — Filters](../assets/guide/16-ai-filters.jpg)

**Filters** sits beside Sort. Choose a time period for ranking metrics (not a publication date), then use the base model search to narrow the chips. Click one or more chips to select them. Models, Images and Videos each remember their own filters for this session. Models also offers model types, on-site generation, made on-site and inclusion of early access. These choices are remembered but inactive on Images and Videos.

For example, select **LoRA**, type `krea` in the panel, select **Krea 2**, then **Apply filters**. The toolbar shows **Filters · 2**. Switch to Images to choose a different base model or browse without filters. Returning to Models restores LoRA and Krea 2. **Reset** restores the last applied choices, **Cancel** discards edits and **Clear all filters** immediately removes the current tab’s filters without clearing your main search, sort or ratings.

![AI Browser settings](../assets/guide/18-ai-settings.jpg)

**Settings → AI Browser** (⌘, or Ctrl+,) controls the catalogue site and shared Images/Videos ratings. Select one or more of PG, PG-13, R, X and XXX. **PG only** is the default. **NSFW only** selects R, X and XXX; adult ratings are for adults only. To browse by rating alone, clear the search box and active filters. Do not type `NSFW` as a username. Civitai may restrict results for anonymous callers or by region. Model listings and their previews remain PG-filtered. These settings do not control the folder downloader.

Preferences save automatically. Changing the site or applicable ratings clears the current results and reloads when online browsing resumes. **Restore Defaults** on the AI Browser tab resets the site to `.red` and ratings to PG only, without changing local thumbnail settings.

For **Images** and **Videos**, selecting a result lazily loads its tag names from Civitai’s internal tag endpoint and shows them under **Tags** in the inspector as clickable links (filtered by the selected ratings and cached per image ID for the session). The public listing API does not include these tags; if the tag request fails, the inspector shows **Unavailable** and the remaining metadata still works. Click any tag to open the **Tag Viewer** — an Images feed filtered to that tag by its numeric Civitai tag ID — with **Back** to return to the previous AI Browser search and **Refresh** to reload the tag feed. Tags from tag-viewer results are clickable too, letting you jump from tag to tag while retaining the original Back destination.

The **Creator** value in an AI Browser result’s inspector is also a clickable link. It opens the **User Viewer** — an Images feed for that uploader’s `username` — with the same **Back** and **Refresh** controls. Clicking a creator from a tag or user viewer switches to that user while keeping the original Back destination.

Choose a sort order beside the search field. The next page loads automatically near the end of the grid or image filmstrip. **Retry page** appears only if paging fails or stalls and keeps earlier results. The count is the number loaded, not the full catalogue. HTTP 451 means the service is unavailable in your region.

### Offline model library

Open **All records** to filter by what is available beside each saved snapshot:

- **Local weights** means at least one listed `.safetensors` file is present, nonempty and matches the recorded size if known. The card shows their combined size. This does **not** mean all files are present or verified. Open a record and use **Verify local file** for SHA-256.
- **Preview only** means an embedded preview but no matching local weights. **Metadata only** means neither. Unlisted files, links, unsafe names and wrong-size files do not count. Check the record for individual file details.
- **With preview** can narrow local weights to records with a still. Filters apply to individual snapshots before grouping. Another snapshot of the same version in a different folder may have different files.

The footer’s **Library** total covers listed SafeTensors across the scan, even while you filter. It counts hard links and shared files once, but separate copies individually. It excludes the JSON records themselves and reports file lengths, not disk blocks. Use **Refresh** after changing files outside AssetVault.

Choose **File → Model Library** (⇧⌘L on macOS, Ctrl+Shift+L on Linux) to enter Library directly, or switch from **Discover** to **Library** in AI Browser. Click **Choose folder…** and select a folder containing saved `.assetvault.json` records. Subfolders are included. Hidden entries and symbolic links are skipped. Weights alone do not create cards. The status bar counts matching versions and records, and warns about unreadable records or scan limits.

- **One card per model version.** If several records describe the same version, the newest matching preview appears first. Use the numbered arrow at the bottom of the card to cycle through the other snapshots, including metadata-only records. Click the card to open the displayed record. Esc returns to the grid.
- **Find locally** with ⌘F or Ctrl+F. Enter words from a title, creator, version, model type, base model, ID, tag, trigger word or listed filename. All words must match a single record, in any order. Narrow by base model, local availability or **With preview**, and toggle **Name A–Z** / **Newest**. The size slider uses the same preference as Discover’s model cards.
- **Refresh** rescans after adding, moving or editing records. **Close folder** forgets the folder and drops the in-memory catalogue without deleting files. Switching modes retains the library until you close it or quit. No library path, query or thumbnail index is saved by AssetVault.

Library does not send queries or paths to the provider. Switching modes does not cancel transfers you already started or recall requests already sent. Discover retains its own separate search and filters.

### Archive a model version

1. In **Discover → Models**, select a model or open its gallery. Choose **Archive model…** in the inspector. Review the version and base model. Changing version clears previous file and preview choices.
2. Version metadata is always included. By default, no weights, previews or generation fields are selected. For a small first archive, leave all options unchecked. The review panel can load catalogue thumbnails, but starting a metadata-only job requires no additional network request.
3. Select any eligible SafeTensor files and click the stills you want. **Previous** and **Next** page through six stills at a time without losing selections. **Include available generation fields and prompts** is optional. A provider may not supply generation data for every example. The displayed file size total covers weights, not preview records.
4. Confirm the current Library folder or choose another one. **Start archive** sets that folder as the current Library and submits a single job to Activity. **Archives are unencrypted.** The operation does not import into a vault or run model files.
5. Check Activity for completion, cancellation or errors. A successful job creates `civitai-<model ID>-<version ID>/` beneath the library folder. It contains selected weights and one portable JSON record per selected preview, or one metadata-only record if no preview was chosen. All listed files remain visible in the record, even when only some were downloaded.

The Library automatically rescans after success if the destination is still open. If you cannot see the new card, check local search and filters. Use the numbered arrow to view additional snapshots. File size and SHA-256 are verified during acquisition; **Verify local file** checks again on demand. A matching hash does not establish execution safety or licensing rights.

**Start archive** refuses existing version folders. To create a separate copy, choose a different destination. A failed preview, generation request, file download or checksum check prevents publication. **Cancel** stops between blocking operations; **Retry** restarts the same choices. An abrupt quit may leave a hidden `.assetvault-archive-*` staging folder. The Library ignores hidden folders.

### Add to an existing archive

Open **Archive model…** for the same version, choose the original **library folder** (not the `civitai-…` subfolder), and enable **Add missing items to an existing archive**. Select the files and stills you want, then click **Start update**.

AssetVault checks selected existing files against the current listing before downloading anything missing. A mismatch stops the update. Previews already present by image ID are skipped, even if you now request prompts. Existing records and personal files stay untouched. A preview without a stable ID cannot be matched reliably; a filename conflict stops publication rather than replacing it.

Activity reports additions or **Already up to date**. Updates stage all transfers first, then add complete files individually. If publication is interrupted, refresh Library and retry to check what is already there and complete missing items. This is not a way to replace damaged files or refresh existing metadata.

### Save and open a model record

Select a model version in the grid inspector or gallery. **Save model record…** writes one unencrypted `civitai-<model ID>-<version ID>.assetvault.json` file in the folder you choose. It does not overwrite a previous record, download anything, or store a vault reference. To keep multiple snapshots of the same version, use different folders or rename the earlier record, keeping the `.assetvault.json` suffix.

To include a picture, open a model in the gallery and select a still. With **Details** visible, wait for the large preview and any generation lookup, then choose **Save with preview…**. The record includes a JPEG of the displayed still (up to 1,600 pixels on its longest edge, not the original image) and any available generation fields such as prompt, negative prompt, sampler and seed. **The picture and prompts are unencrypted.** Use the metadata-only option if you do not want to preserve them. Saving does not request another image or fetch other examples.

Each preview gets its own `-image-<ID>` or, if the ID is unavailable, `-preview-<position>` suffix before `.assetvault.json`. You can save several examples alongside the metadata-only record. If a name already exists, choose another folder or rename the earlier file. Move just the JSON to take that example and its metadata with you.

To inspect it without going online, use **Image Browser → Open** (⌘O) and choose the record. **Open record…** in either AI Browser mode opens the same viewer. In Discover the online catalogue can still load in the background. Use **Copy all metadata** or the individual copy buttons. Press Esc to close.

The record preserves the selected version’s creator, source IDs, base model, trigger words, tags, description, listed files and available permission flags. Neither option embeds weights. If the embedded JPEG cannot be displayed, the viewer shows a warning and retains the readable metadata. Keep separately downloaded files beside the record to see whether their names and sizes match. **Present** does not mean the file was authenticated: opening a record never hashes or executes the weights. Permission flags are a snapshot, not a replacement for the original licence.

### Verify a local file

Open the record and find **Listed files → Local copy**. Choose **Verify local file** to compare a neighbouring file with the SHA-256 in the record. The action is available for regular files with a valid recorded hash and no known size mismatch. Missing files, symbolic links, unsafe names and unavailable checksums are reported without reading the file contents.

The record and **Activity** show progress, bytes and average speed. Cancel from either place. Closing the record leaves the check running; the outcome stays in Activity until cleared or dropped from its 30-job session history. Reopening a record starts fresh rather than trusting an old result. If a file changed while waiting or being checked, reopen the record before trying again.

**SHA-256 matches record** means the file matched the saved checksum at check time. It does not authenticate the record or guarantee that the model is safe. A mismatch never deletes or replaces the file. Verification does not contact Civitai, download data or modify the record.

### Download a model file

Select a model and version. For eligible `.safetensors` weights, **Download model file…** lists filenames and sizes. Choose one, then confirm a destination folder to start or queue the download. Cancel the picker to do nothing. The folder is **not encrypted**. Starting from the gallery returns to the grid and opens Activity.

Activity shows bytes transferred, percentage and average speed. AssetVault checks space and refuses to replace existing files. It publishes the file only if its size and SHA-256 match the listing. This checks integrity, not safety or licensing. **Retry** starts over in the same folder. If a file already exists, choose a different folder from the model menu instead. This saves just the file, not an offline archive.

**Download version media…** opens a review form for images and videos, not model weights. Nothing transfers until **Start Download**. The folder downloader can include mature content and saves unencrypted files, metadata and tracking information. This is not a vault archive.

### Image and model gallery

![Model details and gallery](../assets/guide/17-ai-details.jpg)

In **Images**, double-click a card or select **Open gallery**. The same gallery used for models now shows the image results in their current order. Navigate with ← / → or the filmstrip. Esc returns with the current image selected. Videos open in the native player instead: double-click a video card or select **Play video** in the inspector.

The video viewer uses libmpv for playback. Controls below the picture: **play/pause** (or click the picture / press Space), **−5s** / **+5s** (or ← / →), the **seek bar**, elapsed/total time, and **Mute/Unmute**. Esc or the back arrow closes the player and stops playback. Video playback is native and does not create a vault entry or save the clip. The macOS release app bundles libmpv; the Linux archive needs `libmpv2`/`mpv` installed (source builds on macOS need `brew install mpv`).

**Copy all metadata** at the top of the inspector copies its available fields as grouped text, including multiline prompts and repeated file entries. For local assets the scope is the current inspector tab. This writes to the system clipboard, including when viewing an unlocked vault. Individual copy actions remain available.

Single-click for the inspector. Double-click a card or use **Open model**, Enter or Space to see the selected version's still previews. Use **← / →** or click a filmstrip thumbnail. **Details** (`I`) shows or hides the version selector, files and metadata. Changing version resets the preview to the first still. If no still is available you can still inspect the model and version.

The **Generation** section follows the current still. Copy buttons put the exact displayed field (such as a prompt, seed, trigger words or file hash) on the system clipboard. When the listing advertises metadata without including it, keeping Details visible sends the selected preview’s public image ID to Civitai to fetch its generation fields. Not every preview has a prompt. Drag the inspector's left edge or the filmstrip's top edge to resize; double-click either divider to reset it. These sizes persist independently of the Image Browser Gallery.

**Esc**, Space, the back arrow or `⌘[` (`Ctrl+[` on Linux) returns to the results. **Forward →** or `⌘]` (`Ctrl+]`) reopens the last model, version and preview. Starting a new query, changing the sort, switching tabs or refreshing replaces this history. The download review returns to the model when opened there.

### Activity and media transfers

![Media download review](../assets/guide/19-ai-downloads.jpg)

Open **Activity** in either browser’s status bar or in the media download form. The panel starts collapsed and opens when you start a transfer. Drag its top divider to resize it; double-click to reset to 176 px. Hiding it or switching workspaces does not stop downloads.

The integrated folder downloader uses **civitai.com** independently of the catalogue selector. Check the destination and limits before starting. During a transfer, **Add to queue** saves the form’s current settings for the next job. One transfer runs at a time. Activity shows counts, average files per second when available, and Cancel or Retry controls. Cancel requests a stop; it does not remove files already written. Retry starts another run with the same settings, not a byte-range resume.

The queue and last 30 finished jobs are in memory for this session only. **Clear history** clears the panel’s finished transfer rows and finished ML jobs, not downloaded files, the transfer log or the downloader’s tracking database. On macOS the Dock tile shows a count badge while transfers are active or queued, and clears when the queue is idle.

The Activity panel also includes an **ML** section listing face scans (folders and unlocked vaults) and semantic/Danbooru tag computations, with running progress (for example `12/80 photos · 20 face(s)`), completed summaries, failures and cancellations. Tag jobs are derived/session-only and are discarded when the selection or vault changes; face scan results remain indexed as described in the People section.

## Updates

**AssetVault → Check for Updates…** (or **Settings → Image Browser → Updates**) checks the latest GitHub Release. The app verifies the signed manifest. If a newer version exists, choose **Download update**; once verified and extracted, **Restart & Install** closes AssetVault and relaunches the new version. Native toast notifications appear when an update is available, ready to install, up to date or fails, and a one-time “Updated to AssetVault X.Y.Z” notification appears after the restarted app launches.

Updates normally download a small core archive and preserve the installed tag models (after checking their hashes against the manifest); a model change falls back to the full archive. Checksums and the Ed25519 manifest signature are verified before installation. See [docs/updates.md](updates.md) for the manifest schema, signing key and platform limitations.

## Grid

The Image Browser grid (folders and unlocked vaults) and the AI Browser **Models**, **Images** and **Videos** result grids always show **five columns per row**. Card width scales smoothly to fill the available grid width as the window grows or the sidebar / properties pane is collapsed, instead of jumping between column counts. The offline Model Library keeps its model-card size slider.

## Gallery

Double-click an item or press **Space** or **Enter** on a selection. The gallery
replaces the grid with a charcoal canvas. **Esc**, **Space** or the back arrow
returns to the grid with the current item selected.

- **← / →** and the floating arrows follow the current sort and filter, wrapping
  at either end. Move the pointer over the canvas to reveal the arrows.
- **T** toggles the filmstrip. Click a thumbnail or scroll over the strip to browse.
- **I** toggles File/EXIF. Drag the inspector’s left edge to resize it (260–600 px,
  default 300). Drag the filmstrip’s top edge to change its thumbnail size
  (48–160 px, default 72). Double-click either edge to reset that size.
  The gallery remembers both sizes and visibility separately from the grid.
  Restore Default Layout resets both sizes, shows the strip and hides this inspector.
- **F** hides the bars and inspector without changing preferences. Press **F**
  again or move the pointer and click the exit icon to restore the controls.
- **Window → Toggle Full Screen** (⌃⌘F) enters or exits native macOS full screen.
  It works independently of immersive mode.
- Scroll over the photo or use **+ / −** to zoom. Drag to pan. Click **Fit**, the zoom
  percentage or press **0** to fit. **1:1** or **1** shows actual pixels; double-click the
  photo to switch between fit and actual pixels. For converted formats such as
  HEIC/AVIF, 100% refers to the decoded preview, not necessarily the original.

Face boxes in the Gallery can be toggled off/on with **B**, the eye button in the gallery bar, or **Settings → Image Browser**. Named faces show their label only while hovering over the box.


## 3D models (STL, OBJ, 3MF)

![3D viewer](../assets/guide/05-3d-viewer.jpg)

STL (binary and ASCII), OBJ and 3MF models are rendered to thumbnails by a
built-in software renderer. Double-click a model to open the interactive viewer:

- **drag** — rotate
- **Shift-drag** or **right-drag** — pan
- **scroll** — zoom

## Metadata and EXIF

![EXIF tab](../assets/guide/06-exif.jpg)

Selecting an item fills the right pane:

- **File** — name, format, dimensions, aspect ratio, size, metadata, dates and
  storage path. Dimensions use the original image with orientation applied where
  supported. **EXIF pixels** indicates recorded dimensions instead, which may not
  reflect rotation. Missing dimensions are omitted. Location and AI indicators
  appear under Metadata when available. **Not yet available** means no scan result is cached. **None detected** does not rule out AI generation.
- **EXIF** — decoded metadata grouped into sections (**Image**, **Camera &
  Lens**, **Exposure**, **Dates & Times**, **GPS**), with humanised tag names
  (e.g. *Exposure Time*). Long values are truncated on screen; double-click any
  row to copy the **full** value to the clipboard (a toast confirms).

The panel stays empty ("No file selected") until an item is selected. While the
viewer is open, stepping through images updates the selection and metadata.
## Semantic tags

Selecting a folder photo or an unlocked vault item shows a **Tags** tab beside **File** and **EXIF** in the inspector. It runs two local models and uploads nothing:

- **Search model tags** — **SigLIP 2** scores the photo against the local text-label vocabulary and lists the five closest labels with scores (higher is closer).
- **Danbooru tags** — **WD ViT Tagger v3** (WD14, Apache-2.0) predicts a rating (`general`/`sensitive`/`questionable`/`explicit`), character tags and general Danbooru tags with confidence scores. This is especially useful for Civitai JPGs that have no EXIF metadata.

Tags are computed off the UI thread and cached in memory for the session; vault tags are never written to disk and are cleared when the vault is locked or closed. The models and vocabulary are local; if a model is missing, its section shows instructions to run `scripts/fetch-tag-models.sh`. Release builds include both models and the tag tables. `labels.txt` → `labels.bin` is replaceable via `scripts/make-tag-labels.py` (text tower required) for a custom SigLIP vocabulary.

**HEIC / HEIF / AVIF:** on macOS, tagging (and face scans) decode these through macOS ImageIO (`sips`) into a temporary preview first, using the same private temporary-directory path as the viewer; no plaintext vault image persists. Folder photos and unlocked vault items are both supported. On Windows/Linux, HEIC/HEIF/AVIF analysis is unavailable unless the image has a cached JPEG preview (the same limitation as the viewer).


## Location and maps

![Offline map overlay](../assets/guide/07-map-overlay.jpg)

GPS coordinates are read from EXIF (`GPSLatitude`/`GPSLongitude`, with altitude
when present) and, for files without an EXIF block, from XMP
(`exif:GPSLatitude="51,30.0N"`).

- Items with coordinates get the **pin badge** bottom-left; hovering the card
  shows the coordinates in the badge.
- The **File** tab adds **Location** (`51.50740, -0.12780`) and **Altitude**
  (`12 m`) rows.
- The bottom half of the metadata pane shows an **offline mini-map** (Natural
  Earth 1:110 m land, rendered locally — no network requests, so coordinates
  never leave the machine) with a **scale bar**, a north indicator and an
  **Open in Maps** button (Apple Maps).
- **Click the mini-map** for a larger map overlay: drag to pan, scroll to zoom
  (0.25°–120° span), arrow keys pan, **Esc** closes.

## Creating folders and vaults

![+ New menu](../assets/guide/08-new-menu.jpg)

- **Open** (⌘O / toolbar) — choose a folder or an existing `.pvlib` vault.
- **+ New → New Vault…** (⌘N) — choose where to save the `.pvlib` file, then set
  a password (with confirmation). Key derivation (Argon2id) runs in the
  background.
- **+ New → New Folder…** (⇧⌘N) — create a new folder and add it to the
  folder list.

## Vaults

![Locked vault and unlock dialog](../assets/guide/09-vault-unlock.jpg)

A vault is a single encrypted `.pvlib` file. Vaults are listed in the left pane
with a **closed padlock** when locked and an **open padlock** when unlocked;
their paths are remembered between launches (paths only — passwords are never
stored). Click a locked vault to enter its password (press **Enter** to submit).

![Vault grid with metadata and map](../assets/guide/10-vault-grid.jpg)

When unlocked, the vault shows its items in the grid with the same badges:

- **Add Photos…** or **drag files from Finder onto the grid** (the grid border
  turns blue while dragging) to encrypt files into the vault. Each file is
  stored as an encrypted blob plus a 256 px encrypted thumbnail.
- Selecting a vault item fills the metadata pane (File: name/kind/size/
  modified/AI indicators/location/vault; EXIF parsed from the decrypted blob).
- **AI detection, GPS extraction and EXIF are computed from the decrypted data
  in memory only.** Vault content never touches the plaintext disk caches.

Vaults use the same [gallery](#gallery). The filmstrip reads encrypted
thumbnails into memory, never the folder thumbnail cache. The selected item
is decrypted and decoded off the UI thread (HEIC/AVIF conversion uses a private
temporary directory that is deleted immediately).

## Appearance (light & dark)

![Dark mode](assets/guide/14-dark-mode.jpg)

Switch between light and dark themes with the **moon / sun** button at the
right of the Mac title bar, or **View → Appearance → Light / Dark** in the menu bar.
The grid, metadata pane, dialogs and the offline map all adapt (the map uses a
dark palette in dark mode).

## Menus, shortcuts and About

| Action | Shortcut |
|---|---|
| Open… | ⌘O |
| New Vault… | ⌘N |
| New Folder… | ⇧⌘N |
| Focus search | ⌘F |
| Toggle activity bar | ⌥⌘A |
| Toggle Image Browser sources (grid) | ⌘1 or ⌥⌘S |
| Toggle Metadata Panel | ⌥⌘I |
| Offline Model Library | ⇧⌘L |
| Settings (Image Browser / AI Browser) | ⌘, |
| Toggle light/dark appearance | moon/sun at bottom of activity rail (under User Guide) / View → Appearance |
| Move selection (grid) | ← ↑ → ↓ |
| Resize grid cards | − / + keys or status-bar slider; click the pixel value to reset |
| Open selected item | Enter / Space |
| Switch item in gallery | ← / → (or ‹ / ›) |
| Filmstrip / inspector / immersive view | T / I / F |
| Native Mac full screen | ⌃⌘F |
| Zoom image | Scroll, + / − |
| Fit / actual pixels | 0 / 1 (also ⌘0 / ⌘1) |
| Return to grid | Esc / Space |
| Hide AssetVault / Hide Others | ⌘H / ⌥⌘H |
| Minimize / Zoom | ⌘M / Window menu |
| Quit AssetVault | ⌘Q |
| AssetVault User Guide | ⌘? |
| Close overlay / dialog | Esc |

The User Guide dialog has a table of contents on the left and Previous / Next
buttons at the bottom.

The macOS menu bar contains **AssetVault** (About, Services, Hide/Hide Others/Show
All, Quit), **File**, **Edit** (Undo/Redo/Cut/Copy/Paste/Delete/Select All),
**View**, **Window** and **Help**.

![About dialog](../assets/guide/12-about.jpg)

**Help → About AssetVault** shows the app icon, version, current build short hash
and author (`Rowland Watkins`).

## Tips and limitations

- Background processing (AI flags, thumbnails, GPS) runs per folder and is
  cached on disk (`~/Library/Caches/assetvault/`); vault items are never cached
  on disk in plaintext.
- The mini-map uses 1:110 m land outlines (coastlines/countries); use
  **Open in Maps** for full detail.
- There is no folder watcher — re-open or re-select a folder to refresh after
  files change on disk.
- Vault items can be browsed and viewed; removing items, changing the password
  or exporting files back out are not yet available in the UI.
