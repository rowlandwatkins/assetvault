# Playback source and notice review

**Hold binary publication.** This compares two Apple Silicon debug experiments, not the default Mac release, Linux system packages or Windows runtime. An inventory is not a licence determination. Keep the MIT licence for AssetVault's own source separate from distribution terms for combined binaries.

## Reduced software profile (current experiment)

The [21-library snapshot](playback-software.json) records the complete playback UUID set of `target/playback.UzLRLRJn/AssetVault.app`. The eight local dylibs come from mpv, FFmpeg and now libplacebo; 13 others matched the same 12 Homebrew formulae as before. The reduced set uses **15 source archives and 22 selected texts**. No Vulkan Loader, shaderc or Little CMS dylib was present. The three shaderc resources no longer enter through that dependency. This does not exclude other embedded code. Check libplacebo's vendored headers, generated sources and actual build environment separately.

Add **`--software`** to the review commands below for this specimen, including `--software --app target/playback.UzLRLRJn/AssetVault.app` on the original Mac. Use a separate empty workspace for each set. `review/selected-sources.json` records the effective set; both reference snapshots and current scripts are copied for context. The scripts are not an archive of the previous build commands. Neither profile changes release packaging.

## Original 24-library experiment

[Machine-readable snapshot](playback-macos.json) lists exact dylib names and Mach-O UUIDs, source URLs, archive SHA-256, selected upstream texts, and the installed Homebrew formula digests and licence declarations where applicable. The 24 playback libraries come from 18 source projects. ONNX Runtime is the 25th dylib and is covered [separately](distribution-review.md). The [build experiment](playback-build.md) checked seven libraries against the private prefix before signing; the other 17 matched installed kegs by name and UUID. UUIDs identify builds, not trusted file contents. The ad-hoc signature is not a publisher identity.

All 18 primary archives matched the two experimental pins and 16 formula source pins. Three additional Khronos snapshot hashes were measured at the Git revisions in the installed shaderc formula, **not** separately authenticated by upstream. The 38 selected texts include alternatives and exceptions for review. A text being present does not mean the entire binary uses those terms.

| Project and version (keg revisions included) | Libraries | Evidence and next check |
|---|---:|---|
| mpv 0.42.0 | 1 | GPL options disabled; review `Copyright`, compiled files, LGPL terms and local CoreAudio patch. |
| FFmpeg 9.1 | 6 | avcodec, avfilter, avformat, avutil, swresample, swscale; build reports LGPL 2.1 or later. Retain actual configure output. |
| libass 0.17.5_1 | 1 | ISC; retain copyright and permission notice. |
| Brotli 1.2.1 | 2 | Common and decoder; MIT notice. |
| dav1d 1.5.5 | 1 | BSD-2-Clause; retain both conditions and disclaimer. |
| FreeType 2.15.0 | 1 | Formula selects FTL. Review `docs/FTL.TXT` including required FreeType Project credit with correct year, and third-party modules. |
| FriBidi 1.0.18 | 1 | Formula declares GPL and LGPL. `lib/fribidi.c` and `COPYING` indicate LGPL; check all linked files and generated tables separately from tools. |
| GLib 2.90.2 | 1 | LGPL-2.1-or-later; source `COPYING` points to `LICENSES/LGPL-2.1-or-later.txt`. [Recovered the Homebrew patch and replayed the source edits](macos-bottles.md). Check embedded data paths on a clean host. |
| Graphite2 1.3.15 | 1 | Formula offers alternatives. Upstream `LICENSE` differs in scope and choices; review `COPYING` and individual files before selecting terms. |
| HarfBuzz 15.2.0 | 1 | MIT-style notice plus Microsoft shaping code and data notices; check generated Unicode material. |
| gettext 1.0 | 1 | Only `libintl` observed. Use `gettext-runtime/intl/COPYING.LIB` as evidence, not the tools' top-level GPL alone. |
| Little CMS 2.20 | 1 | MIT notice. |
| PCRE2 10.49 | 1 | BSD-3-Clause; include `LICENCE.md`, review bundled JIT and data. |
| libplacebo 7.387.0 | 1 | LGPL-2.1-or-later; account for generated code, fast_float headers, build resources and formula edits. |
| libpng 1.6.59 | 1 | libpng-2.0; preserve upstream terms and acknowledgements. |
| shaderc 2026.5 | 1 | Apache-2.0; inspect glslang, SPIRV-Headers and SPIRV-Tools separately, including notices and exceptions. |
| libunibreak 8.0.1 | 1 | Zlib; preserve `LICENCE` and check Unicode data attribution. |
| Vulkan Loader 1.4.363.0 | 1 | Apache-2.0 plus file-specific exceptions; inspect headers and generated sources. |

## Repeat the checks

From the repository root, use Python 3.11+, curl and a private directory. The fetch is optional (~116 MiB compressed); never put this directory in an application package. No upstream build script is run. Only selected ordinary files are read from the verified tar streams. The archive cache retains the original compressed bytes regardless of the `.tar` suffix.

```sh
work=$(mktemp -d)
python3 scripts/playback-review.py --out "$work" --fetch
(cd "$work/review" && shasum -a 256 -c SHA256SUMS)
```

Omit `--fetch` to use only `archives/` in a fresh workspace. An existing `review/` or bad cached file stops the run. `review/texts/` is candidate evidence, **not** `THIRD_PARTY_NOTICES.txt`. On the original Mac, add `--app target/playback.08Bsd51j/AssetVault.app` to check the specimen and retain verified `.rb` formula copies, or use just `--app` without `--out` to check locally without fetching. A rebuild or changed keg can fail this historical check. Inspect new output and make a new record; never update identifiers just to pass.

## Remaining release gates

1. Preserve exact toolchain, SDK, generated sources and changes. The [software-profile bottle review](macos-bottles.md) matched all 13 Homebrew-derived code sections, recovered `Patches/glib/hardcoded-paths.diff` and checked the introspection resource. Full source rebuilds and non-English clean-host tests remain outstanding. The libplacebo bottle's SBOM records shaderc 2026.4, but the actual bundled UUID matches shaderc 2026.5. Preserve both build-time and packaged dependency records. The software profile avoids this bottle; retain the original evidence for comparison.
2. Review the actual linked files, embedded code and native advisories. Resolve attribution, corresponding-source, replacement/relinking, signing, installation and patent questions with qualified review. For each approved release, retain immutable sources, modifications, build instructions, notices and checksums alongside the binaries. Test a clean rebuild and replacement of compatible libraries. Do not rely solely on upstream links or publish this partial cache as corresponding source.
3. Windows is separate. The pinned shinchiro DLL reports **`gpl` enabled** in its feature list; see [binary evidence](distribution-review.md). The [MinGW cross-build](playback-windows.md) uses Schannel, WASAPI, software rendering and explicit GPL/nonfree exclusions. Verify runtime configuration, dynamic dependencies, audio, HTTPS and packaged application on Windows. Rust and the helper now recognise the split inventory in the working tree. CI packaging, actual released-client transitions and native Windows testing remain separate gates. Wine verification is not native Windows evidence.
