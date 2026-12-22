# AssetVault distribution and licence review — 2026-12-22

## Status: HOLD — engineering review, not legal clearance

Do not tag or publish v0.5.4 on the basis of this document. Do not publish the inspected AppImage. This review identifies evidence and engineering gaps; it does not provide legal advice, resolve codec patent questions, or replace qualified licence review.

The maintainer has accepted the two manual gates: native Windows updater/hardware acceptance and macOS update-chain/Finder/Trash acceptance. Those acceptances are recorded as maintainer decisions, not independently reproduced here.

Review scope:

- `master` at `f284225`; validated CI branch at `d804988`.
- Native Windows run `51046366080`, artifact `17542546305`. This is an engineering artifact, not a complete tagged full/core release.
- Local 695 MiB Apple Silicon release bundle, ad-hoc signed and strict-deep verified; not a notarized release candidate.
- Existing local 0.5.3 AppImage and extracted AppDir. This is not a v0.5.4 candidate.
- Current notices, Rust dependency inventory, playback review packets, model/asset provenance and packaging scripts.

Repeat the artifact checks on the exact v0.5.4 outputs after any packaging or playback changes.

## Decision update — AppImage discontinued

The maintainer subsequently chose to **drop AppImage completely**. The packaging script and AppImage-only `AppRun` are removed, release CI no longer builds or uploads AppImage artifacts and rejects them if present, and current documentation lists only the portable tarball, `.deb` and pacman package. New builds run with `$APPIMAGE` set retain a legacy migration guard: update checks/downloads are disabled and Settings links to supported Linux downloads. This does not retroactively change v0.5.3 binaries; their users must stop using the built-in updater and migrate manually. The AppImage findings below remain historical evidence for that old artifact; they are not a request to rebuild it. The macOS/Windows playback and notice/provenance decisions remain separate.

## Decision update — GPL-3.0-or-later strategy

The maintainer subsequently selected **GPL-3.0-or-later for new project releases**, including macOS, Windows, Linux and source, while preserving prior MIT releases and all third-party licences. The Windows strategy is a reproducible pinned-source runtime rather than the opaque shinchiro DLL: native candidate run `51095695018` and GPL run `51105468247` passed **331 tests with 3 ignored**, application smoke and 16-DLL packaging, and produced a deterministic source-candidate archive. macOS exact-bottle run `51129164109` also passed **331 tests with 3 ignored**, all 51 locked UUIDs, codesign and packaging. All 42 macOS Homebrew formula recipes were matched to exact bottle digests and source hashes on both Golden Gate and Sequoia evidence sets. Licence metadata and offline source offers are migrated, and deterministic Windows/macOS source archives plus Rust/native notice inventories are complete. **No GPL release is tagged or cleared** until model/guide provenance, final recipient application rebuilds and qualified review are finished.

## Provenance update — synthetic guides, original vocabulary and Natural Earth

A later same-day audit reviewed and hash-pinned all 26 guide JPEGs. It replaced all ten affected AI Browser/People captures (`15`–`24`) with original MPFB/MakeHuman synthetic renders, original programmatic space art, fictional metadata and a debug-only loopback fixture. Exact generators, 34 approved media files, licence texts, capture commands and PNG/JPEG hashes are in `assets/guide/provenance/`; no old Civitai capture was used as an input. The other 16 captures use the recovered original PIL Examples: 19 files regenerate byte-identically and the 3MF entries match with only timestamps varying. Aileron's official foundry page supplies CC0 terms for the embedded fallback font. The People fixture honestly discloses the eight-identity clustering limitation and uses two identities with two views each rather than presenting the seven-plus-one result as accurate grouping.

The byte-for-byte AssetVault vocabulary was replaced with an original 140-label AssetVault list. Two embedding builds were byte-identical and real semantic inference passed. Natural Earth `src/media/land.txt` now regenerates byte-for-byte from pinned commit `ca96624a56bd078437bca8184e78163e5039ad19` using `scripts/build-land-data.py`; its input, terms and test are retained. Package notices now include guide/MakeHuman, Natural Earth and explicit model-provenance status.

These steps resolve the affected **guide images, copied vocabulary and map-data reproduction**, not every model/source right. Seven offline guide-provenance tests and one Natural Earth regeneration test pass; earlier PNGs for captures 01–14 and 25–26 were not retained, so their current JPEGs are explicitly hash-pinned rather than claimed as newly reproduced captures. The onnx-community converter has since been replaced by a reproducible canonical export; WebLI/Danbooru evidence is packaged in `docs/siglip-onnx/`, but qualified dataset and derived-model review remains open. A new source comparison also found that `src/tags/labels.rs` closely mirrors AssetVault' VLBL reader/writer and ranking code, while `src/tags/mod.rs` explicitly identifies a AssetVault port; no explicit upstream AssetVault licence was found. Permission or a clean-room replacement is required for that code. **The release remains on HOLD.**

## Executive findings

| Severity | Finding | Release effect |
| --- | --- | --- |
| Blocker | The AppImage bundles five Intel oneAPI runtime files. FFmpeg links to Intel's OpenCL loader, which links to the other four. Intel's redistribution conditions are not included or satisfied by the current MIT-only package evidence. | **Do not publish this AppImage.** Rebuild without the Intel/OpenCL host chain or obtain qualified clearance with the exact controlling terms. |
| Blocker | Default macOS, Windows and AppImage playback is GPL-enabled. Complete corresponding-source delivery, native notices and recipient build/relink instructions are not ready. | Keep the affected binaries on hold until a GPL-compatible distribution package is complete and reviewed, or change the playback dependency strategy. |
| Blocker | `THIRD_PARTY_NOTICES.txt` is deliberately limited to icons, models and ONNX Runtime. It is not a Rust, native playback, AppImage or complete asset notice roll-up. | Expand and verify notices for the actual files shipped in each package. |
| High | The AppImage collects a rolling host's dependency closure: 182 top-level runtime files and 872 MiB extracted. linuxdeploy rewrites RPATH to `$ORIGIN`; there is no pinned clean build root or recipient-ready source manifest. | Rebuild in a pinned, minimal environment with an explicit dependency policy and generated SBOM/source inventory. |
| High | Existing Mac review evidence is stale for important current binaries; the default Windows shinchiro stack is not the experimental stack covered by the private review packets. | Do not reuse those packets as corresponding source for the current artifacts. |
| High | Initial review found undocumented SigLIP conversion/vocabulary/dataset rights and public Civitai guide material. Guide images and the copied vocabulary have been replaced, and the onnx-community converter has been replaced by a canonical export. Qualified WebLI/Danbooru review and AssetVault source-code provenance remain open. | Keep the release held for qualified dataset/derived-model review and AssetVault permission or clean-room replacement; see `docs/siglip-onnx/README.md`. |
| Medium | Codec patents, vendored downloader provenance and file-level native licence choices still need review. | Track explicitly; package-manager licence metadata alone is insufficient. |

## Exact artifact evidence

### Windows

Run `51046366080` passed 329 tests with 3 ignored, launched the real application successfully and packaged it. Relevant SHA-256 values from the extracted artifact:

| File | SHA-256 |
| --- | --- |
| `assetvault.exe` | `d8d1a06aba5593ea91920992f5cff1f2439ef54a4aa0ed496577d5555213b9a6` |
| `libmpv-2.dll` | `0cdea144d82472c0fa7b74e6184d30cbea123d2bcad9f4f8dec9bded4fccb62a` |
| `onnxruntime.dll` | `348c3d29d6995eee37e3451825eaddb7ea7400be3afda6ca2286b12bc775f042` |
| `THIRD_PARTY_NOTICES.txt` | `76505a17956b60edec60318f7e586cfee8b0d8d69adf56de1ec9ff7751626d46` |

The DLL identifies itself as `mpv v0.42.0-269-gafd386480`; its enabled features include `gpl`, `ffmpeg`, `libplacebo`, `rubberband` and `wasapi`. The pinned development archive is `mpv-dev-x86_64-20261210-git-afd386480c.7z`, SHA-256 `9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5`. The ONNX Runtime archive pin also matched.

This proves the selected bytes and GPL-enabled mpv configuration. It does not enumerate all embedded FFmpeg/codec components or provide their corresponding sources. The experimental MinGW playback packet describes a different stack and must not be substituted for this default DLL's source evidence.

### macOS

The inspected bundle has 51 framework dylibs. Homebrew reports FFmpeg 9.1 revision 1 as `GPL-3.0-or-later`; the bundled codec contains:

- `libavcodec license: GPL version 3 or later`
- `--enable-gpl`, `--enable-version3`
- `--enable-libx264`, `--enable-libx265`

The bundled mpv identifies itself as 0.42.0 and includes `gpl` in enabled features. The application executable SHA-256 is `ba4b4853d0329352104a5c948f4c0f79d5fba8fd7a651d0446c43aedea95ee97`.

`distribution-macos-inventory-2026-12-22.csv` records every current framework hash and UUID. Only **13 of the 21** libraries covered by the existing Mac review packet match that packet by hash. FFmpeg, mpv and libplacebo are among the mismatches; 30 current frameworks are not covered by that packet at all. The packet therefore cannot be represented as corresponding source for this bundle.

### AppImage

`distribution-appimage-inventory-2026-12-22.csv` records all 182 top-level runtime files, distributed hashes, build IDs, host package versions and package-level licence metadata. Package metadata is not a file-level licence determination.

Provenance results:

- **177 files** match Manjaro host packages by ELF build ID, including `libpulsecommon-17.0.so` from the libpulse package.
- **Five files** are Intel oneAPI 2026.0.0 runtime components: `libOpenCL.so.1`, `libimf.so`, `libintlc.so.5`, `libirng.so` and `libsvml.so`.
- Distributed file hashes differ from the original host files because linuxdeploy changes RPATH/RUNPATH to `$ORIGIN` and may otherwise rewrite the files. Build ID matching establishes the sampled origin; it does not make the distributed bytes identical. The RPATH rewriting step must be included in reproduction instructions.

The direct dependency chain is:

```text
libavfilter.so.12 ─┐
                   ├─> libOpenCL.so.1 ─> libsvml.so
libavutil.so.61 ───┘         ├─> libirng.so
                             ├─> libimf.so ─> libintlc.so.5
                             ├─> libintlc.so.5
                             └─> libsvml.so ─> libintlc.so.5
```

The bundled FFmpeg codec reports `libavcodec license: GPL version 3 or later` and a configuration with `--enable-gpl`, `--enable-version3`, `--enable-libx264`, `--enable-libx265` and `--enable-opencl`. The AppImage also contains numerous LGPL/GPL/MPL components, including mpv, x264, x265, rubberband, dvdnav/dvdread, GnuTLS, GLib and others. The CSV is an inventory, not a conclusion that every package-level licence applies to every file.

#### Intel redistribution issue

Intel's compiler `credist.txt` explicitly lists all five files as redistributables, but states that they remain subject to the associated Intel EULA. The inspected oneAPI licensing text includes conditions such as distribution only as part of the licensee's product, executable-only distribution, additional licence restrictions on reverse engineering/decompilation/disassembly, notice preservation, trademark limits, support responsibility and indemnity. It also restricts linking or distributing materials so that they become reciprocal open-source software.

The exact controlling text must be confirmed: the inspected `credist.txt` names the **April 2023** agreement, while the separate oneAPI licensing compilation also contains an **August 2024** text. Neither the required Intel terms nor evidence of satisfying their conditions is in the AppImage. AssetVault's MIT licence does not itself impose Intel's requested reverse-engineering restriction.

Accordingly, the safe engineering decision is **no-publish**. Removing the files from an already built AppDir is not enough: FFmpeg has a direct `NEEDED` entry for OpenCL, so the package must be rebuilt and retested without that host chain, or the exact terms and GPL compatibility must be cleared by a qualified reviewer.

## Corresponding source and notices

The existing `docs/multimedia.md` says its packets are private review material, not complete corresponding source, and its generated catalogues have `release_ready: false`. That limitation remains correct.

For each GPL/LGPL binary actually distributed, prepare and test:

1. Exact original source versions and hashes.
2. All patches, formulae/recipes, compiler flags, generated inputs and vendored dependencies needed to reproduce the corresponding binary.
3. Packaging modifications, including linuxdeploy RPATH rewriting and macOS dylibbundler changes where applicable.
4. Complete copyright/licence notices, including file-level exceptions and alternative licence choices.
5. LGPL recipient relinking/replacement instructions where applicable.
6. A durable, recipient-accessible source-delivery method and a restore/rebuild test from that delivery.
7. Qualified review of the combined work, codec patents and any proprietary runtime terms.

Merely linking dynamically, listing project names, linking to an upstream home page, or disabling a GPL option in a different experimental build does not satisfy this checklist.

### Current notice coverage

- Included: project MIT text; Lucide ISC and Feather MIT; YuNet MIT; SFace Apache-2.0; WD ViT Apache-2.0; ONNX Runtime licence and third-party notices.
- Not included as a complete roll-up: Rust crate copyright/licence texts, native playback libraries, AppImage's 182-file runtime closure, all guide/asset provenance and any required Intel terms.
- The current Rust inventory has **829 target-graph rows** across the three release targets. **66 rows** lack an obvious root notice candidate by filename heuristic. This is not a count of violations; nested notices and upstream releases still need inspection.
- Special Rust entries requiring explicit review include `libmpv-sys` (LGPL-2.1), `option-ext` and `cbindgen` (MPL-2.0), `webpki-roots` (CDLA-Permissive-2.0), Unicode-licensed crates and `self_cell` (Apache-2.0 OR GPL-2.0-only). Build-only dependencies must be distinguished from binary contents.
- The `.deb` copyright file describes AssetVault's MIT code; it is not a complete native/Rust/asset copyright roll-up.

## Models, images and other assets

- ONNX Runtime 1.32.0 archive pins and shipped notices matched. This does not clear other components.
- SigLIP 2 ONNX towers are now exported directly from Google's canonical Apache-2.0 checkpoint with repeated cross-platform hash matches; the onnx-community converter is no longer used. WD identifies Danbooru training images. WebLI and Danbooru terms, limitations, export hashes and numerical validation are packaged in `docs/siglip-onnx/`; qualified dataset and derived-model review is still required.
- All ten affected AI Browser/People guide captures were replaced with original synthetic/programmatic media and fictional metadata. Generators, licence evidence and capture hashes are in `assets/guide/provenance/`.
- `src/civitai_download/` originates from Rowland Watkins' separate MIT-licensed `civitaidownloader`; this does not resolve the separate AssetVault semantic-tag port.
- `src/tags/labels.rs` closely mirrors `AssetVault/src/lib.rs` and `AssetVault/src/media/labels.rs` at `ef79030b63b68d31ec58a4983e9d33ba940bd715`; `src/tags/mod.rs` explicitly identifies a AssetVault port. No explicit original-code licence was found. Obtain permission or complete a clean-room replacement.
- Natural Earth attribution and exact pinned input/generator are now included in `assets/notices/NATURAL_EARTH.txt` and `docs/natural-earth/`; regeneration is byte-identical.
- No release-path embedded font loading was found in the inspected application/GPUI Kit code. GPUI's IBM Plex/Lilex `include_bytes!` occurrences are under `#[cfg(test)]`. Recheck final binaries if font embedding changes; this is not a blanket clearance for every dependency asset.

## Linux system-libmpv packages

The portable tarball, `.deb` and pacman packages use system `libmpv2` rather than shipping the AppImage/Mac/Windows playback closure. This substantially reduces the bundled-native-library scope and avoids the inspected Intel AppImage chain. It does **not** by itself clear dynamic-linking obligations, target-distribution terms, Rust/model/asset notices or codec patents. These packages remain part of the v0.5.4 hold until their actual contents and notices are completed and reviewed.

## Recommended decision paths

### Path A — reduce bundled native risk

Publish only packages that use a reviewed system playback dependency, and defer the AppImage. For macOS/Windows, either require an external reviewed libmpv or adopt a separately reviewed non-GPL playback build. This requires UX, installation, playback and updater retesting. Do not assume that simply turning off `--enable-gpl` resolves all mpv/FFmpeg file-level terms.

### Path B — retain the current macOS/Windows bundles

Complete and test the GPL/LGPL corresponding-source and notice package for the exact default binaries, then obtain qualified sign-off. Independently rebuild the AppImage in a pinned clean environment without the Intel/OpenCL host chain, or clear its exact Intel terms and GPL compatibility. The current AppImage remains no-publish under either path.

### Required before any v0.5.4 tag

- Maintainer selects Path A or Path B and decides whether AppImage is deferred.
- Complete package-specific notices and source-delivery evidence for the chosen path.
- Complete qualified WebLI/Danbooru dataset and derived-model review, and obtain AssetVault permission or complete a clean-room semantic-tag source replacement. The canonical SigLIP export, guide-image replacement and copied-vocabulary replacement are complete but do not clear these items.
- Confirm remaining asset licences and generated inputs.
- Rebuild in a reproducible, minimally provisioned environment; generate an SBOM from that environment.
- Recheck exact final artifacts, native security advisories, codec/patent questions and recipient source restoration/rebuild instructions with a qualified reviewer.

## Review result

**Distribution/licence sign-off is not granted by this engineering review.** The first two manual gates are accepted by the maintainer; distribution remains the release blocker. No release tag or master release push should occur until the chosen path is implemented and the final artifacts pass review.
