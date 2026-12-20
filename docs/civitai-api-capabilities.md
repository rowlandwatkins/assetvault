# Civitai discovery: provider contract and evidence

The old [REST wiki](https://github.com/civitai/civitai/wiki/REST-API-Reference) points to the [developer reference](https://developer.civitai.com/site/reference/). This implementation uses the documented anonymous REST API for listings. The one exception is image/video tag names (see below), isolated behind a fallback because the public listing does not include them.

| Tab | Endpoint and inputs | Sort choices exposed |
| --- | --- | --- |
| Models | [GET /api/v1/models](https://developer.civitai.com/site/reference/models) — full-text `query`, `tag` or creator `username`. `nsfw=false`, 20 per request. | Most Downloaded, Highest Rated, Most Liked, Newest, Oldest |
| Images, Videos | [GET /api/v1/images](https://developer.civitai.com/site/reference/images) — `type=image` or `video`, uploader `username` combined with optional `baseModels`. `browsingLevel` from Settings (default `1`, PG), `withMeta=true`, 24 per request. | Newest, Most Reactions, Most Comments, Most Collected, Oldest |

**Filters.** `GET /api/v1/enums` supplies `BaseModel` and `ModelType`. Models repeats `baseModels` and `types` for multi-selection: a comma-separated `types` value produced HTTP 400 despite the reference. Images and Videos use one comma-separated `baseModels` parameter. All tabs support `period` for ranking metrics; Models additionally supports `supportsGeneration`, `fromPlatform` and `earlyAccess` (include, not exclusively early access). Paid status, price, licensing and arbitrary publication dates are not exposed by the reviewed public listing contract. Avoid filtering only the loaded page as a substitute.

Anonymous Mac checks on both sites returned 125 base choices and 23 types at the time of testing. Each returned HTTP 200 with four items for LoRA + Krea 2, multiple types and bases + Month, Krea 2/SDXL images and Wan Video 2.7/3.0 videos.

**Creator** scopes the current tab to a username. It does not search profiles or fan out into media from several similar usernames. The separate [creator listing](https://developer.civitai.com/site/reference/creators) supports username search with page-based pagination. There is no free-text image/video parameter in the reviewed listing contract. No collection, comic or music search is exposed pending a supported contract.

## Image and video tags

The public `/api/v1/images` payload has no `tags` field; only `/api/v1/models` returns model tags. The website displays image/video tags by calling the internal tRPC procedure `tag.getVotableTags` with `{"id": <imageId>, "type": "image"}` (`type` is lowercase `image` or `model`). A live check for image `152185346` on `.red` returned 27 tags (`standing`, `skull`, `moon`, `beard`, …) mixing `Label` and `UserGenerated` entries with `id`, `name`, `nsfwLevel`, `score`, `upVotes`, `downVotes`, `automated`, `needsReview`, `concrete` and `lastUpvote`.

AssetVault calls `GET https://<site>/api/trpc/tag.getVotableTags?input=…` (also available under `/api/trpc-go/…`) lazily for the selected image/video result, sending `Accept: application/json`, `Origin`, `Referer` and `x-trpc-source: nextjs-react` headers (without site-like headers the endpoint answers `401 Please use the public API instead`). Results are filtered by the current Images/Videos ratings using each tag's `nsfwLevel` and cached in memory per `(site, image ID, ratings)`, bounded to 512 entries. Any failure is non-fatal: the inspector shows `Tags: Unavailable` and the rest of the result metadata still works. The inspector shows `Tags: Loading…` while the request is in flight. Each parsed tag keeps its numeric `id` and `name`; the inspector renders tags as clickable chips.

### Viewing images with the same tag

Live probes confirmed that the public `GET /api/v1/images` listing accepts a numeric `tags` filter: `tags=531` (or comma-separated tag IDs such as `tags=531,2641`) returns images carrying that tag. A tag name in `tag=` is ignored (it returns the unfiltered newest feed), and non-numeric `tags=` values produce HTTP 400. The Tag Viewer is therefore an ordinary Images listing using `tags=<id>` with default filters, query cleared and sort Newest; `Discovery::url` appends numeric `tag_ids` as the `tags` parameter. Clicking a tag opens the viewer with a Back button that restores the previous AI Browser browse/query/sort, and clicking a tag from a tag-viewer result replaces the active tag while keeping the original Back destination.

**Creator / user viewer.** The inspector's **Creator** field is a link for models, images and videos. It opens a User Viewer using the documented media listing with `username=<creator>` (Images tab, default filters, query cleared, Newest sort). The same shared feed-view state handles tag and user views: Back restores the previous browse/query/sort, and opening another tag or creator replaces the active feed view while keeping the original Back destination.

## Paging and preview rules

- Use opaque `metadata.nextCursor`, falling back to the cursor parameter of a same-origin, same-path `nextPage`. Rebuild the request from the existing scope, never follow arbitrary links. Do not mix `query` and `page` on models. Page numbers can repeat the first media page. Stop on absent or repeated cursors; duplicate-only or fully filtered pages advance automatically when a cursor exists, pausing at three consecutive empty pages for explicit retry.
- A new query, tab or sort invalidates previous work. Delay typing by 350 ms. Page errors retain the current cards and cursor. HTTP 429 uses the retry countdown. HTTP 451 reports regional unavailability without an automatic retry.
- Prioritise the virtual list's row range, then one adjacent row in each direction. Up to six in-flight previews, 8 MiB per response, 12 million pixels per decode, 512 px maximum cached edge. Above 96 cached previews retain only the current window. This is not a bound on loaded catalogue metadata or GPU memory. JSON pages are limited to 16 MiB.
- Model previews stay PG. Images and Videos send a `browsingLevel` bitmask (PG 1, PG-13 2, R 4, X 8, XXX 16) and filter returned records against the same selection. NSFW only is 28. Check the numeric level before the legacy rating, which cannot distinguish X from XXX. Unknown or invalid saved masks revert to PG. Missing ratings depend on provider filtering; this is not a guarantee about returned content. A video without a poster does not cause a full video download. The integrated folder downloader has its own content and network behaviour.

## HTTP 400 and search scope

Live Mac probes on both hosts reproduced HTTP 400 for `baseModels=NSFW` (validation path `baseModels[0]`) and usernames containing spaces. `username=NSFW` was accepted as a username, not a content filter. Both hosts accepted `browsingLevel=28` for images and videos with a test username; this validates the syntax, not availability of rated media. Use Settings for ratings. Only known validation paths are surfaced; do not echo raw response bodies or request URLs.

## Site selection

The search prefix selects `civitai.red` (default) or `civitai.com` for catalogue and generation requests. A change repeats the query against the new site. Content settings and origin checks apply to both. The `.red` service also returns `image.civitai.com` CDN links. The integrated folder downloader is not switched by this control.

## Verification

The Linux connection returned HTTP 451 (`REGION_BLOCKED`). On the Mac, anonymous catalogue requests succeeded. A temporary test exercised the actual Rust `Discovery::fetch`, `preview` and `fetch_generation` paths. These counts describe a sample, not fixed expectations:

| Tab | Parsed first page | New on next cursor | Filter + sort tested | Decoded |
| --- | ---: | ---: | --- | --- |
| Models | 19 of 20 | 20 | `landscape`, Highest Rated | cover and large still |
| Images | 24 | 24 | SDXL 1.0, Most Reactions | image |
| Videos | 24 | 24 | SDXL 1.0, Most Reactions | poster, not video playback |

- Stage 4 live check: both `.red` and `.com` returned 24 images, 23 with generation fields, and decoded a large still. `.red` passed cursor, filter, sort, preview and generation checks. Its filtered video request returned HTTP 503 twice; a later request succeeded. Do not interpret failed requests as empty pages.
- The image service returned HTTP 301. Support exactly one HTTPS redirect to `blobs-b2.civitai.com/file/blobs-managed-public/` for previews only. No redirects for API requests.
- The first parsed model page contained 299 versions, 403 file records with hashes and 2,081 stills without inline generation fields. With Details open, an active still advertising `hasMeta` can resolve through `GET /api/v1/images?limit=1&type=image&browsingLevel=1&withMeta=true&imageId=…`. A live lookup returned matching nested `meta.meta` data including a prompt. Check identity, media type and rating before using fields. Reported hashes were not verified against files.
- Stage 5 Mac probes: both sites returned version-specific `files[].downloadUrl` links on the selected host (`/api/download/models/{versionId}`). Anonymous HEAD checks of sample SafeTensor links returned HTTP 307 to the same Civitai delivery bucket on R2. HEAD on the signed destination returned 403; this does not establish whether GET succeeds. AssetVault limits redirects to that exact HTTPS delivery host. No real file GET was attempted.
- No credentials, vault contents, model weights, bulk media transfers or on-screen Mac UI interaction were needed. Folder downloader and video playback are not covered.

A synthetic Linux GPUI run supplied four models followed by forty including the same four IDs. The browser requested the next cursor automatically, showed forty distinct cards and fetched twelve previews at 1200 × 800. Tests cover query escaping, cursor priority, scope retention, type/rating filters and viewport ordering.
