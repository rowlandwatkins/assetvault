# PrismVault — User Guide

PrismVault is a native desktop digital asset manager for macOS, Windows and
Linux. It browses image folders, 3D models and encrypted `.pvlib` vaults, with
metadata, AI-generation detection, GPS location and offline maps, local face
recognition and tags, plus an AI Browser, tag/user viewers and download Activity
for Civitai. This guide covers the current feature set.

> The same guide is available inside the app: **Help → PrismVault User Guide**
> (or ⌘? on Mac, Ctrl+? on Linux/Windows). The Image Browser screenshots use a
> set of 20 synthetic sample files in `~/Documents/Examples` and a synthetic
> demo vault (no personal data). AI Browser captures use a fictional loopback
> catalogue with original synthetic artwork and metadata; People captures use
> original synthetic renders. No public Civitai listings or real face photos
> are shown. Sources, generators and hashes are in
> [`assets/guide/provenance/`](../assets/guide/provenance/README.md). Shortcut
> names below use ⌘ on macOS; substitute Ctrl on Windows and Linux unless noted.

![The in-app User Guide](../assets/guide/13-user-guide.jpg)

## Installing on Mac

Open the `.dmg` file, drag **PrismVault** to **Applications**, then open it from there. It needs an Apple silicon Mac with macOS 15 or later. Move it out of the disk image or Downloads folder before using in-app updates. If you have an older copy called **AssetVault**, you can delete that app once the new one opens; your settings and vaults are kept.

## Installing on Linux

Linux releases are available as a portable `.tar.gz` (with the in-app updater), a `.deb` package for Debian/Ubuntu, and an Arch pacman package. The `.deb` and pacman packages install a `/usr/bin/assetvault` launcher and use the distribution’s `libmpv2` and Vulkan stack; package updates are installed through the package manager. All supported Linux packages need X11/XWayland, a Vulkan-capable driver and a glibc at least as new as the build distribution. **AppImage is discontinued.** New builds run with `$APPIMAGE` set show a migration message and cannot self-update. This does not change older AppImage binaries retroactively: existing users should stop using their built-in updater, download a supported package from GitHub Releases, and migrate manually.

## Overview

![PrismVault main window](../assets/guide/01-overview.jpg)

- **Activity rail** (far left) — activity names are shown by default beside blue icons. macOS supplies runtime SF Symbols, vectorized into scalable SVG paths for HiDPI with padded viewBoxes to protect the icon edges; unavailable symbols and other platforms use the existing Lucide SVG icons, with no symbol artwork bundled. Drag the PrismVault title or empty space on the top row to move the window. Click the icon beside the window buttons or choose **View → Toggle Activity Bar** (⌥⌘A, Ctrl+Alt+A on Linux) to hide the whole rail; this is remembered across launches and animates smoothly. **Settings → Layout → Hide activity names** switches between the labeled rail and the compact icon-only rail, and is also remembered. Restore Default Layout shows names again. The **AI Browser** and **People** rows open those workspaces. On macOS, **⌘1–⌘6** follow Activity-rail order: **1 Image Browser, 2 AI Browser, 3 People, 4 Settings, 5 User Guide, 6 light/dark appearance**. ⌘1 also toggles Sources when Image Browser is already active, matching the icon; **⌥⌘S** remains the direct Sources shortcut. These navigation shortcuts stay out of Gallery so its number-key zoom controls are preserved. Click the highlighted Image Browser row or icon to show or hide the source list (⌘1 / Ctrl+1), or switch from another workspace back to Image Browser. **Settings**, **User Guide** and the light/dark **appearance** action stay at the bottom. On narrow windows, opening the inspector can collapse the source list; use the Image Browser row or icon to bring it back. The labeled rail gives the grid less room, so compact mode provides more columns and toolbar space. **Automatically hide names on narrow windows** is enabled by default below 1000 px; disable it to keep labels at any width, or use **Hide activity names** to force compact mode everywhere.
- **Title bar** — on macOS the 51-point top bar carries the activity-bar toggle at the left, the app title, and the properties-pane toggle at the far right. Their 22-point glyphs retain 36×36-point hit targets. Double-clicking either toggle does not zoom the window; double-clicking empty title/text space does. Windows and Linux use their system title bar and place the activity toggle in the toolbar.
- **Toolbar** — **Open** (⌘O / Ctrl+O) opens a folder, a `.pvlib` vault or a model record.
  On Windows and Linux, choose **Open Folder…** or **Open Vault or Model Record…** first.
  **+ New** creates a new vault (⌘N) or folder (⇧⌘N).
- **Left pane** — a GPUI-kit **Tree** with collapsible **Library** and **Sources** headers. Headers are left-justified, with a right-aligned disclosure arrow visible only on hover—down when expanded and right when collapsed—and children are depth-indented with inline icons. Library contains **All Items**, **Favorites**, and **Hidden** smart filters; Sources contains *Folders* and *Vaults* rows with `FolderOpen` and `LockKeyhole` icons respectively. When no folders or vaults are open, SOURCES has no child rows and the main empty state says **Add a Source to Get Started** with an **Open Source** button. An existing but empty folder keeps **This folder has no images** and **Open Folder**. **DATES** contains **No Date**, **On This Day**, **2000s**, **2010s**, and **2020s**. These filter the current folder or unlocked vault using EXIF capture dates (`DateTimeOriginal`, then `DateTimeDigitized`, then `DateTime`), never filesystem timestamps. **No Date** includes valid images with no EXIF capture date; unreadable metadata is excluded and reported, and items whose dates are still loading are not misclassified. **On This Day** matches the current month/day in the current year and previous four years; decade rows use their calendar ranges. Date metadata is read in the background, and **Show All Items** clears an empty date filter. **PLACES** remains an empty collapsible placeholder for later categorisation. **PEOPLE** lists indexed people, or **No People** when the current source has none. All Items clears search and People restrictions; Favorites uses the existing folder favorites and encrypted vault stars; Hidden shows only hidden items, even when Show hidden images is off. **Insights**, directly beneath **All Items**, aggregates every open folder and unlocked vault into total/photo/video/favorite cards, EXIF capture-date coverage, peak capture times, and hourly, weekday, calendar-month, and yearly charts, plus an On This Day list of photo counts for the current month/day over the past five years. Hover a bar for a rounded bubble above it showing its hour, day, month, or year and the number of photos. The active bar stays fully opaque while sibling bars in that chart fade to 25% with a short transition; other charts are unaffected. Moving between bars keeps their positions fixed and shows exactly one bubble, and leaving the chart restores every bar and hides the bubble. Capture charts and peak highlights count photos only; the overall cards and date-coverage summary still include videos and other items. Below On This Day, **Photography Style** uses compact two-column rows for favorite aperture, common ISO and preferred focal length, calculated from deterministic EXIF buckets with missing values reported. **Cameras Used** shows an inline top-five ranking of EXIF camera models and item counts. **Faces** shows centered cards for items with faces, items without faces and the maximum faces in any item, followed by a top-five ranking of common face counts. Face cards cover current scans of photos only; unscanned, stale, unavailable and index-error counts are reported separately rather than treated as zero faces. Folder face indexes are read-only, and unlocked vault face bundles are decrypted only in the background. Locked vaults are excluded, hidden items are included, and missing EXIF dates are reported rather than estimated. The photo details behind these figures are saved, so later visits and **Refresh** read only new or changed photos, and leaving the page part-way keeps what was already read. Details saved for a vault are encrypted with a key from that vault and cannot be read while it is locked. That setting separately controls whether hidden items appear in All Items or Favorites. Use **↑/↓** to move through rows and **←/→** or click a header to collapse or expand it with animated height and opacity. Opening or adding a folder or vault automatically returns to Image Browser and expands Sources with the same animation, cancelling any temporary narrow-window inspector displacement. New rows grow into place and removed rows shrink out; Reduced Motion is respected. Merely launching with Sources collapsed does not override that preference. A bottom icon-only **+** action opens **New Chapter…**, a divider, **New Person…** and **New Group…**, a divider, **New Location…**, a divider, and **New Source…**. **New Source…** picks an existing directory; the other four items are disabled placeholders until their creation workflows are implemented. Opposite the **+**, a circular percentage indicator shows metadata/thumbnail processing for the selected folder or import progress for the selected vault, with source/count details in its accessibility label; it hides when idle. Click a folder or unlocked vault to show it in the grid; click a locked vault to unlock it. Close a row with × (vault files are left on disk). Toggle the pane with the Image Browser icon or **View → Toggle Sidebar** (⌥⌘S). Hiding/showing sources animates the panel and resizes the grid continuously.
- **Search and sort** share the main toolbar by default. They apply only to the current folder or unlocked vault.
- **Grid** — virtualized thumbnails in a **responsive two-to-five-column grid**.
  Column count targets comfortable cards of roughly 140 px or more as the window,
  sources pane or properties pane changes size. Folders and vaults share the grid.
  Single-click selects an item (blue ring + bold filename, metadata updates);
  double-click opens it. Hovering a card shows its full name in a pill at the
  bottom of the grid and expands the pin badge. Arrow keys move the selection
  and **Enter** / **Space** opens the selected item. The AI Browser Models,
  Images and Videos grids are also responsive; the offline Model Library keeps
  its own model-card size slider. Captions can wrap to two lines, long names use
  middle elision, and keyboard selection shows the full-name pill.
- **Metadata pane** (right, default open on wide windows) — with no selection it shows a
  folder/vault overview; selecting an item shows **File**, **EXIF**, **Tags** and **People**
  as icons in a centered segmented capsule, with accessible names and descriptive tooltips, plus a location mini-map when the selected item has GPS data. Toggle with
  the **properties collapse icon** at the far right of the Mac title bar
  (or top toolbar), **View → Toggle Metadata Panel** (⌥⌘I), or the divider
  handle. Opening and closing animates smoothly while the grid resizes with it. The Name row includes a favourite heart; Location rows include map and coordinate-copy actions; Path/Vault rows include reveal and copy-path actions.
- **Status bar** — item count, folder scan status and the **Activity** button
  for transfers and local tasks. Processing progress (`done/total` and
  percentage) appears here only for jobs lasting longer than 400 ms and
  disappears on completion.

## Folder and vault overview

With nothing selected, the inspector normally shows the entire folder or unlocked vault without tabs, even during a search. It lists item count, total file size (not encrypted storage overhead), formats by frequency, geotagged items and AI indicators. Metadata counts are partial while scanning. Select a thumbnail to slide the **File / EXIF / Tags / People** tabs into view. Switching items keeps the tabs in place. Press **Esc** in the grid to return to the overview; the People tab remains available with its selection empty state and **Open People** action, while the other tabs slide away. The next selection restores the last tab you used. Esc in the viewer closes the viewer first.

Select a metadata section heading or its chevron to collapse or expand that section. **Storage** and **Other** start collapsed to reduce density, and your choices persist across launches in `inspector.json`. The arrow rotates while the section’s height and opacity animate smoothly; Reduce Motion is respected, and headings expose their expanded state to accessibility clients. Metadata, Settings and Activity have independent scrollbars; Settings also keeps its Done/action footer visible.

The same file stores folder favourites by canonical path. Vault favourites use encrypted star records inside the `.pvlib`, so vault item names and paths are not added to plaintext preferences. Empty People states use a clear primary message, one primary action and a quieter **Open People** link.

Folder thumbnails may regenerate once to honour EXIF orientation. Original files are not changed. Older thumbnails embedded in vaults are not rewritten. Long folder and vault names ellipsize within Sources so the row action buttons remain inside the panel and available on hover.

## Resize and restore the layout

Drag the right edge of Sources or the left edge of the inspector, above or below the toggle arrow. Double-click a divider to restore just that width (160 px for Sources, 300 px for the inspector). The browser remembers widths and explicit visibility choices across restarts. Below roughly 1000 px the inspector yields automatically to protect the grid. Opening it manually at that width temporarily hides Sources; closing it restores Sources. An explicit Sources choice is not undone. Source and inspector transitions are animated and reversible while the responsive grid changes column count and card width.

**View → Restore Default Layout** or **Settings → Layout → Restore Default Layout** reopens both side panels at their default widths, shows activity names, and returns search and sort to the main toolbar. It leaves display preferences and badges alone. **Restore Defaults** resets all Image Browser preferences, including the layout and labeled activity rail. **Settings → Layout → Hide activity names** independently selects the compact icon-only rail without hiding the whole activity bar. **Automatically hide names on narrow windows** is enabled by default below 1000 px; disable it to keep labels visible at any width.

**Liquid Glass navigation (prototype)** is off by default. On macOS 26+, enabling it applies `NSGlassEffectView` to the normal Image Browser activity rail and visible Sources panel. Gallery, People, AI Browser, other workspaces, Reduce Transparency, Increase Contrast, and unavailable systems keep the opaque UI. Restore Default Layout turns the prototype off. This is a local prototype: layout and interaction can be tested with the GPUI driver, but offscreen captures do not prove desktop refraction and real-window visual acceptance is still required.

## Image Browser settings and grid badges

Open **PrismVault → Settings…** (⌘, on Mac, Ctrl+, on Linux) or choose **Settings…** from the toolbar’s sliders icon. Enable **Put search and sort on a second bar** to try a separate row without changing the current query or sort. Changes save immediately. Close with **Done** or Escape.

**Time format** switches between a 12-hour clock (2 PM) and a 24-hour clock (14:00) in Insights and for the Added, Created and Modified dates in the side panel. The times roll up to the 24-hour clock and down to the 12-hour clock, unless Reduce Motion is on. EXIF fields are always shown as the camera recorded them.

**Restore Defaults** returns to the 12-hour clock, turns on filenames, extensions, format badges, AI and location indicators, turns off uncropped fitting and returns search to the main toolbar. Earlier saved choices are preserved until you change or reset them. Image Browser columns respond automatically to available space, so there is no Image Browser thumbnail-size slider; use the slider in the offline Model Library to change its model cards.

For quick changes click the **Display Options** sliders icon. Toggle filenames, file extensions, extra format badges, AI indicators and location indicators independently. GIF and 3D badges remain visible. On very small cards, routine format and HDR/SDR labels yield to the image while GIF, 3D, AI and location cues are prioritized. **Fit thumbnails without cropping** shows the entire thumbnail inside its square. Hover or keyboard selection reveals the full filename; hiding badges does not turn off metadata processing.

The app remembers these display settings and the Model Library card size across launches in `assetvault/display.json` under the system configuration directory. The file contains only display settings, not names, paths or vault content.

| Badge | Position | Meaning |
|---|---|---|
| **AI** (pink) | top-left, or directly below SDR when both appear | Filename or embedded metadata matches an AI indicator; this does not prove origin |
| **Location pin** | bottom-left | Image has GPS coordinates (hover the card to expand the badge with coordinates) |
| **Format** (colour-coded) | top-right | JPG, PNG, GIF, WEBP, HEIC, AVIF, BMP, TIFF, **3D** |
| **SDR** | top-left | Standard-dynamic-range HEIF detected in the background; AI stacks below it when both are present |
| **HDR** | below the format badge on the right | HDR HEIF detected in the background; no dynamic-range badge for unknown, unreadable, or non-HEIF data |

![HDR and SDR badges with the sort menu open](../assets/guide/02-sort.jpg)

Thumbnails are generated in the background (4 workers, disk-cached) along with
AI detection, GPS extraction, and HDR/SDR detection; the progress bar in the
status bar shows progress.

## Searching and sorting

![Search](../assets/guide/03-search.jpg)

Press **⌘F** or click the search box to filter the current folder or unlocked
vault by filename. Matching ignores case and includes the extension (try `.jpg`).
The status bar shows `N of M items`. Clear with × or, when nothing matches,
**Clear search**. Gallery arrows and the filmstrip follow only matching items.

Each unlocked vault keeps its own search and sort while you switch sources. Reselecting a vault clears the temporary People restriction along with its filter chip.

A vault permits one cooperating writer at a time. If it is already open elsewhere, close that session before unlocking it again. This is not a synchronisation protocol: do not edit copies of the same vault concurrently through a cloud drive. Closing a vault releases its session and clears related viewing state; an in-flight read can finish, but its results are discarded. Activity uses generic encrypted-item labels instead of decrypted filenames.
Switching away does **not** lock the vault. Use [**Lock**](#vaults) to lock it, or
close its sidebar row with × to lock it and remove it from the list. Unlocking
requires the password and starts unfiltered.
There is no saved search history or separate vault index. See [search and indexing](search-and-indexing.md).

![Sort menu](../assets/guide/02-sort.jpg)

Click the sort button (e.g. **Name ↑**) to choose **Date**, **Name**, **Size**
or **File type**, and **Reverse order**. Defaults: Name/Type ascending,
Date/Size descending (newest/largest first).
## People — local face recognition

Click the **People** icon in the activity rail (between AI Browser and Settings) to open the native People workspace for the current folder or unlocked vault. It runs entirely on this computer: YuNet detects faces with five landmarks and SFace creates 128-dimensional embeddings via ONNX Runtime on the CPU. Nothing is uploaded.

When the current source has no indexed people, **PEOPLE** shows **No People**. The workspace shows **No People Yet**, followed by **Add your first person to get started** and an **Add Person...** button. The button opens a source picker if no folder or vault is selected; otherwise it starts the same local face-detection and grouping workflow as **Scan faces**. Indexed names appear under **PEOPLE**, and clicking one filters the image grid to that person's photos. While adding or editing a name, Gallery and workspace shortcuts are suspended so letters including **i** and **t** enter the text normally. Shortcuts resume after **Save** or **Cancel**.

The properties capsule's **People** tab complements that workspace rather than replacing it. For the selected folder photo or unlocked vault item, it shows real detected-face thumbnails, detection scores, named/unknown totals and assignment state. **Scan faces** starts the same local scan, **Open People** opens the full workspace, the person button applies the existing photo filter, and **Edit person** reuses the rename/merge dialog. An unassigned folder face offers **Add to Person** to create and name a cluster. Empty states distinguish no selection, no indexed faces and an active scan. Folder crops load asynchronously; encrypted vault crops are decoded only from the unlocked session's in-memory records, and cached thumbnails are invalidated after scans, edits and vault close.

Choose **Scan faces** to index the current folder or unlocked vault (JPEG, PNG, WebP, BMP, TIFF, GIF, HEIC, HEIF and AVIF; HEIC, HEIF and AVIF work on Mac and Windows). To add a missed face manually, select an image, open the properties **People** tab and choose **Add missing person…**. This works with empty or populated face lists. Adjust the new box and choose **Add face** once the preview is ready; Cancel leaves the index unchanged. Detection and embedding run locally, then the new face is clustered and saved in the folder SQLite index or encrypted vault bundle. Existing people and face captures are not replaced.

Later scans skip unchanged folder files and saved vault results. In a vault, progress counts photos and faces only after the encrypted result is saved. A photo with no faces still counts as scanned. Unreadable photos are skipped; a save failure stops the scan. If **Activity → Local tasks** shows **Partial** or **Failed**, resolve the problem and choose **Scan faces** again. Saved results are kept, and unsaved photos are retried. Each detected face is grouped into a suggested cluster (person). Clusters appear as native face cards with a representative crop, name and photo/face counts. When saved, an optional profile image and a human-readable lifespan or age line appear on the card too.

- Folder face data and person details live in the local SQLite index (`faces.sqlite` in the app data directory). Vault face boxes, embeddings, cover crops and names are stored encrypted inside `.pvlib` as face embedding bundles. Birth/death dates and profile images use separate encrypted person-details records in the same vault; existing face bundles keep their format. Face data and details are loaded only in memory while the vault is unlocked and are never written to the plaintext SQLite index. Renaming or merging in a vault rewrites the affected encrypted bundles and details records.
- Clicking a person card in a vault filters the unlocked vault grid to that person's items; the same filter chip clears it. Locked vaults show no face data.

- Click a person card to switch back to the Image Browser filtered to that person's photos in the current folder. A **Person: Name** chip beside the search box clears the filter.
- In an unlocked vault, a rename, merge or removal saves all affected photos together. Gallery corrections and reassignments use the same encrypted save path. If a save fails, the previous face data stays visible. Resolve the problem and retry the edit; there is no need to scan again. Removing the last face from a photo does not mark it for rescanning.
- **Drag a person card onto another card** and drop it to merge the two clusters into one person: the target card keeps its name (or adopts the dragged card's name if the target is unnamed). The target card highlights while a compatible card is dragged over it; dragging a card onto itself is ignored. This works for both folders and unlocked vaults (vault bundles are rewritten encrypted). Existing target details take priority, while blank target fields can be filled from the source person.
- **Click the person's name** (or **Unnamed person**) on a card for a quick inline rename: type a name, then press Enter or click **Save**; **Cancel** or Esc leaves it unchanged. This shortcut edits only the name. The pencil icon and "click the name to edit" hint mark the editable field.
- Click the **…** button on a person card to open **Person details**. Edit the name, **Date of birth** and optional **Date died** using `YYYY-MM-DD`, then choose **Save details**. A death date cannot precede the birth date. **Choose image…** center-crops the selected picture to a square, resizes it to 256×256 and stores a JPEG; **Remove** deletes the profile image and restores the representative face cover. The same dialog merges into another person. Folder details are columns in `faces.sqlite`; vault details are encrypted inside `.pvlib` and remain unavailable while locked.
- **Right-click a person card** to remove a false detection: **Remove this face capture** removes the cover face shown on the card (the person disappears when no faces remain), and for multi-face clusters **Remove all N faces in this person** removes the whole person from People. Original photos and vault items are untouched; folder scans skip unchanged files and vault scans skip scanned items, so removed false positives stay removed until the image changes or is rescanned. Person details are preserved while any of that person's faces remain and are removed with the person after the last capture is deleted.
- In the Gallery, detected faces are outlined with native GPUI boxes and names appear on hover. Toggle face boxes on/off with **B**, the eye button in the gallery bar, or **Settings → Image Browser → Show face boxes in the gallery**. Zoom and pan keep the boxes aligned with the image.
- **Correct a face position:** click a face box to enter edit mode; drag the box to move it, or drag its corner handles to resize; then click **Confirm position** (or **Cancel** / Esc). PrismVault re-detects and re-embeds the face inside the chosen rectangle, updates the folder SQLite index or encrypted vault face bundle, and re-clusters it while carrying over the old name if the previous cluster had only that face. A standard landmark fallback is used if the detector misses an atypical/profile face.
- **Correct a face label:** right-click a face box and choose **Rename person…** to rename that person cluster (the existing rename/merge dialog opens, with other people in a scrollable dropdown list to merge into), or **Move face to another person…** to move only that face to an existing person from a scrollable list or a new unnamed person. The rectangle's label updates immediately and the folder SQLite index or encrypted vault face bundle is rewritten.
- **Remove a false detection:** right-click a face box and choose **Remove face from image**. Only the selected detection is deleted; the original folder photo or encrypted vault item is never modified. Other faces and people remain, scan markers are retained so an unchanged false positive is not immediately recreated, and overlays, crops, editors, and People summaries refresh. A confirmation toast states **“Removed face from image. The original photo is unchanged.”** Person details are preserved while any of that person's faces remain and are removed with the person after the last capture is deleted.
- Scanning is opt-in per folder/vault. The CPU backend works everywhere. On macOS the Auto backend uses CoreML (MLProgram) for YuNet detection while keeping the tiny SFace embedder on CPU (measured faster); set `ASSETVAULT_FACE_BACKEND=gpu` for CoreML on both or `ane` for Core ML CPU + Neural Engine, or `cpu` to force CPU. Native sessions fall back to CPU if they cannot initialize. Windows DirectML and Linux OpenVINO are detected when the bundled/loaded ONNX Runtime includes them; the current Windows/Linux bundles ship the CPU runtime, so they run CPU until an EP-enabled runtime is bundled.
- **Settings → Image Browser → Face recognition** shows the current `ASSETVAULT_FACE_BACKEND` value, requested mode, effective Detector and Embedder backends, and the loaded ONNX Runtime library. The environment variable is read at startup, so restart PrismVault after changing it.


## Image text and keywords

Open the properties **Tags** tab and choose **Edit image text & keywords** to add or change a caption and comma-separated keywords. Current values appear as copyable metadata, and Escape or Cancel leaves them unchanged.

Folder captions and keywords are stored in a `version: 1` sidecar named `<image-file-name>.assetvault-meta.json` next to the image, written atomically. Older sidecars without a version field are read as version 1; unsupported versions are rejected. Captions are limited to 256 UTF-8 bytes; up to 32 keywords are allowed, each limited to 64 bytes. The reserved `caption:` prefix cannot be used as a keyword.

In an unlocked vault, captions are split at UTF-8 boundaries into indexed encrypted concept records and reconstructed in order. Keywords use the existing encrypted concept model, and each edit is applied as one grouped encrypted commit. No plaintext caption sidecar or inspector-preferences entry is created for vault items.

## AI Browser — online discovery

![AI Browser — Models](../assets/guide/15-ai-models.jpg)

Select **AI Browser → Discover** to contact Civitai. To browse offline without starting Discover, use **File → Model Library** (⇧⌘L). The Models, Images and Videos tabs in Discover browse each feed in a responsive grid whose column count and cards adapt to the window. The dropdown inside the search box chooses **civitai.red** (default) or **civitai.com**. The app remembers your choice. Switching sites sends the current search to the new site and starts a fresh results list. Unlike folder and vault search, this sends the text you enter to the provider. Choose the search field before typing:

- **Models:** model text, tag or creator username.
- **Images / Videos:** uploader username (letters, digits and underscores). This is not a prompt search. Choose base models in **Filters**, not in the search box.

![AI Browser — Filters](../assets/guide/16-ai-filters.jpg)

**Filters** sits beside Sort. Choose a time period for ranking metrics (not a publication date), then use the base model search to narrow the chips. Click one or more chips to select them. Models, Images and Videos each remember their own filters for this session. Models also offers model types, on-site generation, made on-site and inclusion of early access. These choices are remembered but inactive on Images and Videos.

For example, select **LoRA**, type `krea` in the panel, select **Krea 2**, then **Apply filters**. The toolbar shows **Filters · 2**. Switch to Images to choose a different base model or browse without filters. Returning to Models restores LoRA and Krea 2. **Reset** restores the last applied choices, **Cancel** discards edits and **Clear all filters** immediately removes the current tab’s filters without clearing your main search, sort or ratings.

![AI Browser settings](../assets/guide/18-ai-settings.jpg)

**Settings → AI Browser** (⌘, or Ctrl+,) controls the catalogue site and shared Images/Videos ratings. Select one or more of PG, PG-13, R, X and XXX. **PG only** is the default. **NSFW only** selects R, X and XXX; adult ratings are for adults only. To browse by rating alone, clear the search box and active filters. Do not type `NSFW` as a username. Civitai may restrict results for anonymous callers or by region. Model listings and their previews remain PG-filtered. These settings do not control the folder downloader.

Preferences save automatically. Changing the site or applicable ratings clears the current results and reloads when online browsing resumes. **Restore Defaults** on the AI Browser tab resets the site to `.red` and ratings to PG only, without changing local display settings.

For **Images** and **Videos**, selecting a result lazily loads its tag names from Civitai’s internal tag endpoint and shows them under **Tags** in the inspector as clickable links (filtered by the selected ratings and cached per image ID for the session). The public listing API does not include these tags; if the tag request fails, the inspector shows **Unavailable** and the remaining metadata still works. Click any tag to open the **Tag Viewer** — an Images feed filtered to that tag by its numeric Civitai tag ID — with **Back** to return to the previous AI Browser search and **Refresh** to reload the tag feed. Tags from tag-viewer results are clickable too, letting you jump from tag to tag while retaining the original Back destination.

![AI Browser — clickable image tags and creator](../assets/guide/22-ai-image-tags.jpg)

![Tag Viewer — images with the same tag](../assets/guide/23-ai-tag-viewer.jpg)

The **Creator** value in an AI Browser result’s inspector is also a clickable link. It opens the **User Viewer** — an Images feed for that uploader’s `username` — with the same **Back** and **Refresh** controls. Clicking a creator from a tag or user viewer switches to that user while keeping the original Back destination.

![User Viewer — images by the same creator](../assets/guide/24-ai-user-viewer.jpg)

Choose a sort order beside the search field. The next page loads automatically near the end of the grid or image filmstrip. **Retry page** appears only if paging fails or stalls and keeps earlier results. The count is the number loaded, not the full catalogue. HTTP 451 means the service is unavailable in your region.

### Offline model library

Open **All records** to filter by what is available beside each saved snapshot:

- **Local weights** means at least one listed `.safetensors` file is present, nonempty and matches the recorded size if known. The card shows their combined size. This does **not** mean all files are present or verified. Open a record and use **Verify local file** for SHA-256.
- **Preview only** means an embedded preview but no matching local weights. **Metadata only** means neither. Unlisted files, links, unsafe names and wrong-size files do not count. Check the record for individual file details.
- **With preview** can narrow local weights to records with a still. Filters apply to individual snapshots before grouping. Another snapshot of the same version in a different folder may have different files.

The footer’s **Library** total covers listed SafeTensors across the scan, even while you filter. It counts hard links and shared files once, but separate copies individually. It excludes the JSON records themselves and reports file lengths, not disk blocks. Use **Refresh** after changing files outside PrismVault.

Choose **File → Model Library** (⇧⌘L on macOS, Ctrl+Shift+L on Linux) to enter Library directly, or switch from **Discover** to **Library** in AI Browser. Click **Choose folder…** and select a folder containing saved `.assetvault.json` records. Subfolders are included. Hidden entries and symbolic links are skipped. Weights alone do not create cards. The status bar counts matching versions and records, and warns about unreadable records or scan limits.

- **One card per model version.** If several records describe the same version, the newest matching preview appears first. Use the numbered arrow at the bottom of the card to cycle through the other snapshots, including metadata-only records. Click the card to open the displayed record. Esc returns to the grid.
- **Find locally** with ⌘F or Ctrl+F. Enter words from a title, creator, version, model type, base model, ID, tag, trigger word or listed filename. All words must match a single record, in any order. Narrow by base model, local availability or **With preview**, and toggle **Name A–Z** / **Newest**. The Model Library’s size slider (160–340 px) controls its model-card size; Discover’s Models, Images and Videos grids adapt their column count to available space.
- **Refresh** rescans after adding, moving or editing records. **Close folder** forgets the folder and drops the in-memory catalogue without deleting files. Switching modes retains the library until you close it or quit. No library path, query or thumbnail index is saved by PrismVault.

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

PrismVault checks selected existing files against the current listing before downloading anything missing. A mismatch stops the update. Previews already present by image ID are skipped, even if you now request prompts. Existing records and personal files stay untouched. A preview without a stable ID cannot be matched reliably; a filename conflict stops publication rather than replacing it.

Activity reports additions or **Already up to date**. Updates stage all transfers first, then add complete files individually. Keep the library and archive folders in place until Activity finishes. If PrismVault reports that the archive folder changed, check the original folder and reselect the correct library before retrying. If publication is interrupted, refresh Library and retry to check what is already there and complete missing items. This is not a way to replace damaged files or refresh existing metadata.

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

Activity shows bytes transferred, percentage and average speed. PrismVault checks space and refuses to replace existing files. It publishes the file only if its size and SHA-256 match the listing. This checks integrity, not safety or licensing. **Retry** starts over in the same folder. If a file already exists, choose a different folder from the model menu instead. This saves just the file, not an offline archive.

Media downloads use temporary files and refuse to overwrite existing media or metadata sidecars. A failed transfer can be retried; choose a separate empty destination if filenames conflict. Sorting leaves conflicts and cross-volume moves in place. Interrupted transfers can leave hidden `.assetvault-media-*.part` files.

**Download version media…** opens a review form for images and videos, not model weights. Nothing transfers until **Start Download**. The folder downloader can include mature content and saves unencrypted files, metadata and tracking information. This is not a vault archive.

The downloader skips a tracked item only when the same quality and download context still have a matching file in that destination. Choosing another folder or deleting the file makes it eligible again. **Allow re-download** bypasses tracking but never authorises overwriting. Older history without file identity may cause a fresh transfer attempt. These checks are not checksum verification.

Tag downloads save a dated CSV summary in each tag folder with matching history. If a report already exists, the next one uses `-2.csv`, `-3.csv` and so on, leaving the earlier report intact. **CSV reports: … failed** means a report could not be generated or saved. Check the destination and permissions; successfully downloaded media is still available.

If Activity reports **Sidecars: … already existed** or **… failed**, the downloaded media was saved but its new metadata text file was not. Existing files are preserved. Only newly saved pairs are sorted into model folders. Check the output folder before retrying: a tracked media file is not downloaded again just to repair a missing sidecar.

### Image and model gallery

![Model details and gallery](../assets/guide/17-ai-details.jpg)

In **Images**, double-click a card or select **Open gallery**. The same gallery used for models now shows the image results in their current order. Navigate with ← / → or the filmstrip. Esc returns with the current image selected. Videos open in the native player instead: double-click a video card or select **Play video** in the inspector.

The video viewer uses libmpv for playback and retains the shared application title bar and activity rail, keeping the picture and player header below the macOS window controls. If the interface falls behind, it shows the newest available frame rather than replaying a backlog. Controls below the picture: **play/pause** (or click the picture / press Space), **−5s** / **+5s** (or ← / →), the **seek bar**, elapsed/total time, and **Mute/Unmute**. Esc or the back arrow closes the player and stops playback. Video playback is native and does not create a vault entry or save the clip. The macOS release app bundles libmpv; the Linux archive needs `libmpv2`/`mpv` installed (source builds on macOS need `brew install mpv`).

**Copy all metadata** at the top of the inspector copies its available fields as grouped text, including multiline prompts and repeated file entries. For local assets the scope is the current inspector tab. This writes to the system clipboard, including when viewing an unlocked vault. Individual copy actions remain available.

Single-click for the inspector. Double-click a card or use **Open model**, Enter or Space to see the selected version's still previews. Use **← / →** or click a filmstrip thumbnail. **Details** (`I`) shows or hides the version selector, files and metadata. Changing version resets the preview to the first still. If no still is available you can still inspect the model and version.

The **Generation** section follows the current still. Copy buttons put the exact displayed field (such as a prompt, seed, trigger words or file hash) on the system clipboard. When the listing advertises metadata without including it, keeping Details visible sends the selected preview’s public image ID to Civitai to fetch its generation fields. Not every preview has a prompt. Drag the inspector's left edge or the filmstrip's top edge to resize; double-click either divider to reset it. These sizes persist independently of the Image Browser Gallery.

**Esc**, Space, the back arrow or `⌘[` (`Ctrl+[` on Linux) returns to the results. **Forward →** or `⌘]` (`Ctrl+]`) reopens the last model, version and preview. Starting a new query, changing the sort, switching tabs or refreshing replaces this history. The download review returns to the model when opened there.

### Activity and media transfers

![Media download review](../assets/guide/19-ai-downloads.jpg)

Open **Activity** in either browser’s status bar or in the media download form. The panel starts collapsed and opens when you start a transfer. Drag its top divider to resize it; double-click to reset to the default 360 px (earlier saved heights are respected). Hiding it or switching workspaces does not stop downloads.

The integrated folder downloader uses **civitai.com** independently of the catalogue selector. Check the destination and limits before starting. During a transfer, **Add to queue** saves the form’s current settings for the next job. One transfer runs at a time. Activity shows counts, average files per second when available, and Cancel or Retry controls. Cancel requests a stop; it does not remove files already written. Retry starts another run with the same settings, not a byte-range resume.

The queue and last 30 finished jobs are in memory for this session only. **Clear history** applies to the current tab and keeps active work, downloaded files, the transfer log and the downloader’s tracking database. On macOS the Dock tile shows a count badge while work is active or queued, and clears when the queue is idle.

Activity has **Tasks** and **Downloads** tabs. **Tasks** summarizes media metadata, thumbnails, machine learning and vault imports, with local job details. **Downloads** summarizes downloads, hashing and archives, with the transfer queue, cancellation, retry and history. Each tab has its own stage summary, ETA, scroll position, finished-job toggle and Clear history action.

**Pending** means work left to do: queued, active and retryable unfinished work. **Processed** counts successful completions only; failed, cancelled and skipped work is reported separately in row details and job history. Rows include progress bars in their natural units—files, bytes or model operations—and indeterminate work never receives a fabricated percentage. An ETA appears only when recent throughput samples support it, using the latest-finishing required active stage. Stages appear only when real producers report work. When no estimate is available, no redundant tab/status summary is shown; an available estimate appears simply as **About … left**.

For face scans, **new** means the face joined an identity created for that photo and **known** means it joined an identity already present before that photo; these are clustering assignments, not recognition-accuracy scores. Running imports can be cancelled from Activity. Tag jobs are derived/session-only and are discarded when the selection or vault changes; face scan results remain indexed as described in the People section.

![Activity — Local tasks](../assets/guide/25-activity-local-tasks.jpg)

## MCP — local automation

PrismVault 0.6.0 can run as a **headless MCP 2025-11-25 stdio server** for local clients and scripts. Start it with explicit roots, for example `assetvault mcp-stdio --root /path/to/Photos`, or add `--allow-mutations` to permit favorites, keyword edits, and vault unlocking. See [the MCP guide](mcp.md) for client configuration, all eight tools, and examples, and the **[capability matrix](mcp-capabilities.md)** for a direct explanation of supported and unsupported operations.

Clients receive opaque source/asset IDs rather than supplying paths. Dotfiles, symlinks, and hidden items are always excluded in this release. Mutations are disabled unless explicitly enabled at process launch. Vault passwords are requested through MCP elicitation, never tool arguments; clients must mask them and avoid logging them. An unlocked MCP vault holds the normal writer lease until `lock_vault` or process exit, so do not open it in the GUI or another writer at the same time.

The published 0.6.0 `list_sources` response also includes absolute root paths; current development builds omit that field for a stricter opaque-source boundary. Pi 1.11.0's built-in MCP extension currently has no password-elicitation UI, so vault unlocking requires a client that supports elicitation; PrismVault will not accept a password as a tool argument instead.

This first MCP release does not drive a running GUI or share its unlocked sessions. It does not expose arbitrary filesystem access, hidden items, full-image resources, imports, person renaming/merging, deletion, compaction, or password changes. External edits are not pushed into a running GUI; close the GUI before mutating the same roots or preferences.

## Updates

**PrismVault → Check for Updates…** (or **Settings → Image Browser → Updates**) checks the latest GitHub Release. The app verifies the signed manifest. If a newer version exists, choose **Download update**; once verified and staged, **Restart & Install** closes PrismVault and relaunches the new version. Native toast notifications appear when an update is available, ready to install, up to date or fails, and a one-time “Updated to PrismVault X.Y.Z” notification appears after the restarted app launches.

Updates normally download a small core archive and preserve the installed tag models (after checking their hashes against the manifest); a model change falls back to the full archive. Checksums and the Ed25519 manifest signature are verified before installation, and core models are rechecked after copying. On Linux and Windows, keep the portable app in its own dedicated folder, separate from personal files, downloads and vaults. The updater refuses mixed-use folders, unknown files and incomplete replacement packages. It needs write permission and free space to stage the complete replacement beside the installation. On macOS the staged app bundle is checked with `codesign --verify --deep --strict` before the old and new bundles are exchanged atomically.

![Settings — Updates and recovery](../assets/guide/26-settings-updates.jpg)

After a confirmed update, **Show previous installation** in Updates reveals the retained backup; quit PrismVault before restoring it. Do not modify `.assetvault-update-*` staging folders while an update is pending. The latest previous installation is kept; on macOS and Linux, an older unchanged updater-managed copy may be moved to the system Trash after three tracked successful launches (never permanently emptied; Windows cleanup remains manual). See [update recovery and retention](updates.md#recovery-and-retention) before restoring or deleting a backup.

> **Upgrading from PrismVault 0.5.0–0.5.2:** those versions shipped an older installer that cannot safely replace itself. Do not use **Restart & Install** in the old app. Quit it, back up vaults separately, download the **full** archive for your system, verify its SHA-256, and install it in a **new, separate folder** (or separate Mac app location). Open the new copy, check its version and location, then update shortcuts; keep the old copy until satisfied and never open the same vault in both versions at once. This one-time installation does not create an automatic backup. Subsequent compatible releases can use the in-app updater. See the [upgrade note](update-release-note.md).
>
> **SigLIP model-pin transition:** v0.5.4 changes `vision_model_fp16.onnx`, so **PrismVault 0.5.3 and earlier also need one full archive once** before later core updates. Core updates preserve tag models only when their hashes exactly match the new manifest; the WD model pin is unchanged.

## Grid

The Image Browser grid (folders and unlocked vaults) and the AI Browser **Models**, **Images** and **Videos** result grids use **two to five columns per row**. The layout targets cards of roughly 140 px or more before adding a column, then scales card width smoothly as the window, activity bar, or sources/properties panes change. Panel transitions are reversible mid-animation and respect the system Reduce Motion setting. The offline Model Library keeps its model-card size slider.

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
  (e.g. *Exposure Time*). Labels are right-aligned and long values wrap across
  lines instead of being truncated; double-click any row to copy the **full**
  value to the clipboard (a toast confirms).

The panel stays empty ("No file selected") until an item is selected. While the
viewer is open, stepping through images updates the selection and metadata.
## Semantic tags

Selecting a folder photo or an unlocked vault item shows a **Tags** tab beside **File** and **EXIF** in the inspector. It runs two local models and uploads nothing:

- **Search model tags** — **SigLIP 2** scores the photo against the local text-label vocabulary and lists the five closest labels with scores (higher is closer).
- **Danbooru tags** (not in the Microsoft Store version) — **WD ViT Tagger v3** (WD14, Apache-2.0) predicts a rating (`general`/`sensitive`/`questionable`/`explicit`), character tags and general Danbooru tags with confidence scores. This is especially useful for Civitai JPGs that have no EXIF metadata.

Tags are computed off the UI thread and cached in memory for the session; vault tags are never written to disk and are cleared when the vault is locked or closed. The models and vocabulary are local; if a model is missing, its section shows instructions to run `scripts/fetch-tag-models.sh`. Release builds include both models and the tag tables, except the Microsoft Store version, which has only SigLIP 2. `labels.txt` → `labels.bin` is replaceable via `scripts/make-tag-labels.py` (text tower required) for a custom SigLIP vocabulary.

**HEIC / HEIF / AVIF:** on macOS, tagging (and face scans) decode these through macOS ImageIO (`sips`) into a temporary preview first, using the same private temporary-directory path as the viewer; no plaintext vault image persists. Folder photos and unlocked vault items are both supported. On Windows, the system's own image codecs decode them in memory; see [Tips and limitations](#tips-and-limitations) for the extensions some PCs need. On Linux, they cannot be analysed or shown.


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

### Right-click commands and folder manager

Right-click an Image Browser folder or vault image card (or press **Shift+F10**) for **Open**, **Hide/Unhide**, **Reveal** (folder cards), **Copy Path** or **Copy Item Name**, **Command…**, **Add Folder…**, **Manage folders**, **New Vault…**, **Open Vault…**, and **Fullscreen**. The grid background and AI Browser cards do not use this menu. **Command…** also opens with **⌘C** on macOS or **Ctrl+Shift+P** on Linux and Windows; Copy and Paste inside text fields keep their normal behavior.

The command palette filters commands live as you type, including case-insensitive and fuzzy label matches. Use **↑/↓** to change the selection, **Enter** to run it, and **Esc** to close it. **Add Folder…** adds an existing directory to Sources; **Open Vault…** accepts a PrismVault `.pvlib` file. **Manage folders** lists current Sources with **Open** and **Remove** actions. Remove only detaches the folder from Sources—it never deletes files from disk.

**Hide** removes an image from the current grid without deleting the original. Enable **Settings → Show hidden images** to display hidden cards and choose **Unhide** to restore one. The **Library → Hidden** row is a dedicated smart filter that shows only hidden items even when that setting is off. Folder hides are remembered as canonical paths in `inspector.json`; vault hides are stored as encrypted concepts inside the `.pvlib`, with no plaintext filenames or hidden markers written to preferences.

## Vaults

![Locked vault and unlock dialog](../assets/guide/09-vault-unlock.jpg)

A vault is a single encrypted `.pvlib` file. Vaults are listed in the left pane
with a **closed padlock** when locked and an **open padlock** when unlocked;
their paths are remembered between launches (paths only — passwords are never
stored). Click a locked vault to enter its password (press **Enter** to submit).

An unlocked vault stays unlocked until you lock it, close it or quit. Click
**Lock** above its photos to lock it, or choose **File → Lock All Vaults**
(⌘L, or Ctrl+L on Windows and Linux) to lock every vault at once. Locking stops
any import into the vault; photos already added are kept.

![Vault grid with metadata and map](../assets/guide/10-vault-grid.jpg)

When unlocked, the vault shows its items in the grid with the same badges:

- **Add Photos…** or **drag files from Finder onto the grid** (the grid border
  turns blue while dragging) to encrypt files into the vault. **Activity → Local tasks** opens automatically. Additional drops onto the same vault join the current import. Each original and its available thumbnail are committed together. Committed items appear in the grid as the import progresses, subject to search and filters.
- **Cancel** stops further work. A write already underway can finish. Previously committed items stay in the vault. Closing the vault cancels pending paths; switching sources does not. To continue later, select the files again: identical content is skipped even under a different filename.
- The summary counts new items, duplicates, unreadable or changed sources, oversized files and originals saved without thumbnails. **Partial** means some items were saved but others failed. **Failed** means none were added and at least one failed. A vault write error stops the batch; unreadable inputs do not. History contains no source filenames or paths.
- Select regular files, not symlinks or folders. The photo importer currently accepts **up to 512 MiB per original**. This is not a total memory limit; decoding and encryption require additional memory. Large AI model files still belong in the folder-based Library.
- Selecting a vault item fills the metadata pane (File: name/kind/size/
  modified/AI indicators/location/vault; EXIF parsed from the decrypted blob).
- **AI detection, GPS extraction, EXIF, and HDR/SDR detection are computed from
  the decrypted data in memory only.** Vault content never touches the
  plaintext disk caches.

Vaults use the same [gallery](#gallery). The filmstrip reads encrypted
thumbnails into memory, never the folder thumbnail cache. The selected item
is decrypted and decoded off the UI thread (on Mac, HEIC/AVIF conversion uses a
private temporary directory that is deleted immediately).

## Appearance (light & dark)

![Dark mode](../assets/guide/14-dark-mode.jpg)

Switch between light and dark themes with the **moon / sun** button at the
bottom of the activity rail (under **User Guide**), or **View → Appearance →
Light / Dark** in the menu bar. In the Gallery (where the activity rail is not
shown), the same toggle is at the right of the Mac gallery title bar. The grid,
metadata pane, dialogs and the offline map all adapt (the map uses a dark
palette in dark mode). The choice applies for the current session.

## Menus, shortcuts and About

| Action | Shortcut |
|---|---|
| Open… | ⌘O |
| New Vault… | ⌘N |
| New Folder… | ⇧⌘N |
| Lock All Vaults | ⌘L (Ctrl+L on Linux/Windows) |
| Command palette | ⌘C (Ctrl+Shift+P on Linux/Windows) |
| Image Browser card context menu | Shift+F10 or right-click an image card |
| Focus search | ⌘F |
| Toggle activity bar | ⌥⌘A |
| Activity-rail navigation | ⌘1 Image Browser · ⌘2 AI Browser · ⌘3 People · ⌘4 Settings · ⌘5 User Guide · ⌘6 appearance |
| Toggle Image Browser sources (grid) | ⌥⌘S, or ⌘1 when Image Browser is already active |
| Toggle Metadata Panel | ⌥⌘I |
| Offline Model Library | ⇧⌘L |
| Settings (Image Browser / AI Browser) | ⌘, |
| Toggle light/dark appearance | moon/sun at bottom of activity rail (under User Guide) / View → Appearance |
| Move selection (grid) | ← ↑ → ↓ |
| Model Library card size | Use the Model Library size slider (160–340 px) |
| Open selected item | Enter / Space |
| Switch item in gallery | ← / → (or ‹ / ›) |
| Filmstrip / inspector / immersive view | T / I / F |
| Native Mac full screen | ⌃⌘F |
| Zoom image | Scroll, + / − |
| Fit / actual pixels | 0 / 1 (also ⌘0 / ⌘1 in Gallery) |
| Return to grid | Esc / Space |
| Hide PrismVault / Hide Others | ⌘H / ⌥⌘H |
| Minimize / Zoom | ⌘M / Window menu |
| Quit PrismVault | ⌘Q |
| PrismVault User Guide | ⌘? |
| Close overlay / dialog | Esc |

The User Guide dialog has a table of contents on the left and Previous / Next
buttons at the bottom.

The macOS menu bar contains **PrismVault** (About, Services, Hide/Hide Others/Show
All, Quit), **File**, **Edit** (Undo/Redo/Cut/Copy/Paste/Delete/Select All),
**View**, **Window** and **Help**.

![About dialog](../assets/guide/12-about.jpg)

**Help → About PrismVault** shows the app icon, version, current build short hash
and author (`Rowland Watkins`).

## Licensing and third-party notices

PrismVault’s own code is MIT licensed (see `LICENSE`). Bundled libraries, models and
other assets retain separate terms. Release packages may include optional `SOURCE-OFFER.md` source information
and an offline `THIRD_PARTY_NOTICES.txt` for icons, models and ONNX Runtime
(inside `Contents/Resources` on macOS; at the package root on Windows and
Linux). Notices cover icons, models, ONNX Runtime, Rust dependencies and native
playback components. See [licensing](licensing.md) and [the distribution review](distribution-review-2026-12-22.md)
for source-delivery status and outstanding redistribution items.

## Tips and limitations

- Background processing (AI flags, thumbnails, GPS) runs per folder and is
  cached on disk (`~/Library/Caches/assetvault/`); vault items are never cached
  on disk in plaintext.
- The mini-map uses 1:110 m land outlines (coastlines/countries); use
  **Open in Maps** for full detail.
- The open folder refreshes by itself a moment after files are added, changed,
  renamed or removed. Changes made by another computer on a network drive may
  not be noticed; select another folder and come back to refresh.
- Vault photo imports process one original at a time into a vault (512 MiB
  limit per original) with background Activity progress and cancellation.
  This is not a streaming-encryption or process-wide memory limit. Large AI
  model weights belong in the unencrypted folder-based Model Library.
- A vault permits one cooperating writer at a time; do not open or edit copies
  concurrently in two app instances or through a cloud-synced folder. This is
  not a synchronisation protocol.
- Vault items can be browsed, viewed and imported; removing items, changing the
  password or exporting files back out are not yet available in the UI.
- Updates from 0.5.0–0.5.2 require the one-time separate full installation; the SigLIP vision-pin transition also requires 0.5.3 and earlier to install one full archive once
  described above; later portable updates need a dedicated app folder. Keep
  backups until you have confirmed the new version launches and opens your data.
- HEIC, HEIF and AVIF photos work on Mac and Windows, but not yet on Linux.
  Windows needs **HEIF Image Extensions** from the Microsoft Store, plus **HEVC
  Video Extensions** for HEIC or **AV1 Video Extension** for AVIF. Many PCs
  already have them. Restart PrismVault after installing them. Photos added to a
  vault without them are kept, but have no thumbnail.
