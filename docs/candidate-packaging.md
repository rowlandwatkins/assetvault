# Offline candidate packaging rehearsal

**Local engineering use only.** This deliberately creates no updater manifest, signature, release name, installation or network request. It does not modify CI or either portable updater allowlist. Never put the output in a release job or live installation. The [working-tree updater](updates.md#windows-runtime-transition-working-tree-only) recognises this Windows layout for testing. Previously released clients and the release workflows have not been migrated. The Mac app is already ad-hoc signed; the packager does not re-sign it.

## Inputs

Use Python 3.11+ and trusted local build outputs in a private workspace. Prepare the normal pinned assets and application binaries first. These commands do not build Rust or fetch models. Linux requires `readelf`; Windows packaging runs on Linux with the MinGW binutils. Mac checking requires `codesign`, `dwarfdump`, the recorded software-profile app and the matching Homebrew kegs. The Mac UUID check is intentionally specimen-specific: a rebuild requires new input review.

```sh
work=$(mktemp -d)
python3 scripts/package-candidate.py --out "$work/linux" linux --binary target/release/assetvault

# Mac: generate the archive cache once (omit --fetch with a prepared cache).
python3 scripts/playback-review.py --software --fetch --out "$work/mac-review"
python3 scripts/package-candidate.py --out "$work/mac" macos \
  --app target/playback.UzLRLRJn/AssetVault.app --cache "$work/mac-review/archives"

# Preferred experimental Apple Silicon specimen. Same nine upstream NAME.tar
# files as Windows; no compiler packages or bottles.
python3 scripts/package-candidate.py --out "$work/private" macos-private \
  --app target/playback.43mLZjb5/AssetVault.app --cache "$NINE_ARCHIVES"
python3 scripts/package-candidate.py --verify --out "$work/private" macos-private \
  --app target/playback.43mLZjb5/AssetVault.app --cache "$NINE_ARCHIVES"

# Windows: first follow playback-windows.md to build, stage and record the DLLs.
# Set DLLS, IMPORTS and ORT to the staging directory, original imports.json and
# the x64 onnxruntime.dll extracted from the verified Microsoft 1.32.0 ZIP.
python3 scripts/playback-review.py --windows --fetch --out "$work/win-review"
python3 scripts/package-candidate.py --out "$work/windows" windows \
  --binary target/x86_64-pc-windows-gnu/debug/assetvault.exe \
  --dlls "$DLLS" --imports "$IMPORTS" --ort "$ORT" --cache "$work/win-review/archives"
```

`--fetch` belongs only to the separate evidence preparation step. Each packaging output must be a **new directory**. Keep output separate from its inputs. Treat any failure as incomplete; inspect it and retry into another new directory. The last file written is `SHA256SUMS`. To repeat verification, rerun the same packaging command with `--verify` before the platform argument, using the original checkout, cache, DLL report and build inputs. Verification reconstructs the expected file inventory and source evidence, including snapshots of documentation and scripts. Changes to those inputs can require a new rehearsal. Checksums are not signatures or evidence of trusted authorship.

## What is checked

- `candidate.json` describes the full archive's filenames, sizes, Unix permission bits and SHA-256 values, plus the two exact omissions for core. The core variant excludes **only** `vision_model_fp16.onnx` and `wd-vit-tagger-v3.onnx`. Both archives include the project licence and existing offline notices. Verification streams members without extracting them, rejecting missing, duplicate, additional, modified, linked and incorrectly permissioned entries.
- Linux uses the portable tar layout and a system `libmpv.so.2` dependency. No playback binaries or upstream source packet are bundled for Linux. The SONAME check is not a distribution-specific dependency or licence audit.
- Windows checks the application import, the 16-DLL graph, the separate original import report and the extracted ONNX Runtime digest. The Windows source review includes eight upstream projects plus Vulkan-Headers, **not** complete MinGW toolchain/runtime sources. The reviewed compiler runtimes, FreeType's internal zlib, generated files and notices still need review. See [Windows experiment](playback-windows.md).
- Both Mac profiles check the signed application and exact resource layout. `macos` checks 21 playback UUIDs and matching formulae. `macos-private` checks [13 signed library hashes](playback-private.json), the separate signed ONNX file and the reachable Mach-O graph from the executable through mpv. Foreign RPATHs, external playback references, missing or mixed files and crossed profiles fail. Core alone is not a valid signed application until the two exact tag models are restored. See [Mac inventory](playback-review.md).
- `evidence/` is **outside** both Mac and Windows application archives. It contains only selected pinned upstream archives, candidate texts, build and review materials and, only for `macos`, verified formula copies. For `macos-private`, see the additional `evidence/private/` inputs rather than the historical inventories included by the common review script. Generate the [multimedia packet](multimedia.md) separately for offline rebuilding. It is neither a complete corresponding-source delivery nor an approved set of playback notices. It must not be represented as such. The existing `THIRD_PARTY_NOTICES.txt` still covers only the selected icons, models and inference runtime.

## Private Mac application checks

`ditto` extracted both ZIPs into new directories. The core seal failed before restoration as expected. Copying only the two omitted models from verified full restored it without re-signing. Both trees matched all 34 hashes, passed execute-bit, plist and deep strict signature checks, and launched under disposable homes. GPUI found Settings and dyld recorded all 13 local playback libraries.

**Separate Gallery exercise, not packaged end-to-end playback.** The unmodified app accepts trusted Civitai HTTPS URLs, not arbitrary local media. A disposable, network-denied debug build seeded four Videos results with placeholder thumbnails and mapped only their four fixed names to synthetic files at the mpv load boundary. No fixture hook was added to the product. We ran it against copies of Frameworks from each extraction, confirming all 13 loader paths. GPUI screenshots showed moving test patterns paused after a seek. For each 16-second H.264 (silent 48 kHz AAC), HEVC, VP9 and AV1 clip, state traces confirmed pause, +5 seconds, mute, −5 seconds, resume and Escape. Each run paired 13 starts and stops, including eight rapid grid double-click/open/back cycles and a final successful reopen. A missing clip reported an error; AV1 played on the next selection.

**Live follow-up (macOS 27.2.1).** Checked every file in the retained unmodified private debug app against the full candidate inventory (34/34) and verified its strict deep signature. With a fresh HOME, GPUI driver and default PG selection, anonymous `civitai.red` discovery returned 48 videos with visible thumbnails. Two distinct public previews played. The first paused at 0:02/0:08, sought to 0:07 and back, resumed, stopped at the end and replayed from the start. Mute state persisted through replay. Escape returned to the selected grid card. Closing a reopening clip after 200 ms and double-clicking a different card produced the second title and frame. Loader tracing showed 13 local playback libraries and no Homebrew paths. `ps -M` line counts dropped from 29 to 12 and 30 to 11 after Escape; these are spot checks, not proof of leak-free teardown.

This uses the exact full payload, not a fresh extraction or a release-signed build. Live codec, audible output, A/V sync, long-session memory use and clean-host behaviour remain unverified. No public frames or URLs are needed as test fixtures.

## Rehearsal results

| Local specimen | Full / core regular files | Additional checks |
|---|---:|---|
| Linux x86-64 release executable | 20 / 18 | Extracted core executable retained its execute bit; system libmpv resolved. |
| Windows x86-64 GNU debug executable | 34 / 32 | PowerShell 7 / .NET on Linux extracted core; restoring the two tag models reproduced all 34 full file hashes. Nine source archives and 16 candidate texts. Not native Windows. |
| Apple Silicon debug application | 42 / 40 | `ditto` extracted both archives. Full and core-restored copies passed plist, execute-bit and strict deep signature checks. The restored app launched with the GPUI driver under an isolated HOME. Fifteen source archives and 22 candidate texts. |
| Apple Silicon private debug application | 34 / 32 | Full 591,719,436 bytes; core 68,383,333. Both 712,682 bytes smaller than the corresponding 21-library debug ZIP. |

All eight archives were read back and separately verified. In a separate PowerShell 7 rehearsal on Linux, the helper moved a synthetic legacy installation aside for the actual Windows full candidate, then replaced that candidate with the core copy after restoring its two tag models. All 34 hashes matched after each move and both previous directories survived. This used generated inventory inputs, stubbed process creation and no live install or signing keys. Run `python3 scripts/test-package-candidate.py` for offline synthetic regressions. Neither these checks nor real local archives establish clean-host compatibility, signed update recovery, notarisation, Windows DLL locking, redistribution clearance or CI release readiness.
