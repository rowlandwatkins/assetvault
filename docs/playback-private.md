# Apple Silicon playback without Homebrew runtime libraries

**Experimental only.** `--private-macos` builds all 13 playback dylibs from pinned sources. It does not change the normal bundle, CI, update service, earlier 21-library specimen or ONNX Runtime. This is not a release approval, a complete source offer or proof of a clean-host installation. Homebrew tools were available during development.

## Rebuild and verify

Use an Apple Silicon development host with Xcode, Python 3.11+, Meson, Ninja, Jinja2, pkg-config, make, patch, tar and the SDK (tested Xcode 27.2, Meson 1.12.1, Ninja 1.13.2). From a trusted, independently verified `macos-private` review tar extracted into a fresh directory, or a matching checkout with the same `sources/`:

```sh
work=$(mktemp -d)
for name in first second-longer; do
    bash scripts/build-playback.sh "$work/$name" --private-macos --offline sources || exit 1
done
python3 scripts/playback-repro.py --private-macos "$work/first/runtime/lib" \
    "$work/second-longer/runtime/lib" > "$work/comparison.json" || exit 1
cmp "$work/first/private-loads.json" "$work/second-longer/private-loads.json"
```

Without `--offline sources` the build downloads pinned archives. For independent network isolation we prefixed the build command with `sandbox-exec -p '(version 1)(allow default)(deny network*)'` after provisioning tools. Do not use that restriction for loopback HTTPS tests. Never point the build at an existing installation.

- Uses the same nine upstream archives as the MinGW playback experiment, **not** Windows binaries, compiler packages or Homebrew formula revisions. The six FFmpeg libraries, mpv and libplacebo use the [shared native recipe](playback-build.md#native-build-comparison). macOS retains CoreAudio, Secure Transport and the mpv CoreAudio patch. Vulkan-Headers are a compile input, not a Vulkan Loader dependency.
- Builds dav1d 1.5.5, FreeType 2.15.0 with Apple system zlib, FriBidi 1.0.18, HarfBuzz 15.2.0 and libass 0.17.5 with CoreText. libass uses private HarfBuzz directly. FreeType's optional HarfBuzz auto-hinting integration is disabled: `auto_features=disabled` did not disable this combo option. CMake found a Homebrew copy despite the isolated pkg-config path. The new guard rejected that initial specimen.
- No GLib, gettext, PCRE2, Brotli, Graphite2, libpng or libunibreak runtime dependencies. The first five private projects replace five Homebrew libraries; the remaining eight dylibs (including both Brotli libraries) are absent. Do not assume parity for compressed fonts, colour glyphs, specialised shaping or Unicode line breaking.
- `private-loads.json` follows the load commands from mpv through the exact private library set. Non-system dependencies must be local `@loader_path` aliases. An unexpected RPATH or external reference stops the build. `--private-macos` comparison checks payloads and aliases, excluding `pkgconfig/` and `cmake/` development metadata. The tests do not rule out all runtime file lookups or host header use.

## Caption and application checks

Run with an isolated HOME and synthetic input. Use a complete matching checkout for Rust tests and bundling, not merely the playback source tar.

```sh
lib="$work/first/runtime/lib"
mkdir "$work/home"
clang -Wall -Wextra -Werror -I"$lib/../include" scripts/test-coretext.c \
    -L"$lib" -lass -o "$work/captions"
HOME="$work/home" LANG=fr_FR.UTF-8 DYLD_LIBRARY_PATH="$lib" "$work/captions"
# From the checkout, with the development encoder and OpenSSL 3 available:
python3 scripts/test-playback.py "$lib/libmpv.2.dylib" --audio coreaudio
ASSETVAULT_PLAYBACK_PREFIX="$work/first/runtime" bash build-app.sh debug
```

Two network-denied builds in different paths matched all 13 installed files and 19 aliases (13,768,208 payload bytes; comparison JSON SHA-256 `c00fe9013838b6ac637f833432274e93c9524f617b62f74445e16450e37fab6b`). Each passed eight player tests and four loopback TLS checks with silent AAC. A separate developer harness decoded 20 synthetic 128×128 AV1 frames through FFmpeg's libdav1d decoder on each build. Ninja records for the seven Meson projects showed no `/opt/homebrew` or `/usr/local` include paths. This is not cross-machine reproducibility.

The timed in-memory libass test checked CoreText selection, nonempty output during each cue and no output before or after. Latin, Arabic and Japanese samples rendered on both builds and with relocated Frameworks. Logs showed Helvetica, Geeza Pro and PingFang fallback. The Japanese sample logged failed attempts to open a reserved PingFangUI font before using a locally available PingFang asset. Pixel counts are not visual or linguistic validation. No claim of an in-app caption UI.

**Confirmed missing-glyph case (macOS 27.2.1).** With AssetsV2, /Library/Fonts, Homebrew and networking denied, the original test incorrectly passed 968 pixels for `日本語字幕` despite libass reporting terminal fallback failures for all five characters. The revised harness checks the pinned libass 0.17.5 `fontselect` diagnostic per cue (recheck its wording on upgrades). Intermediate font-open failures alone are not fatal. The separate explicit Hiragino Sans cue selected the system W4 face and passed with 1,513 pixels. It does not rescue the failed automatic fallback or change application behaviour.

To reproduce on the development host, put the compiled probe in `MacOS/check` beside `Frameworks/` containing copies of the relocated libraries (link `Frameworks/libass.9.dylib` directly). Use a scratch HOME and run from that parent directory:

```sh
rule='(version 1)(allow default)(deny network*)(deny file-read* (subpath "/System/Library/AssetsV2")(subpath "/Library/Fonts")(subpath "/opt/homebrew"))'
HOME="$work/home" LANG=ja_JP.UTF-8 sandbox-exec -p "$rule" MacOS/check
```

With both `ja_JP.UTF-8` and `fr_FR.UTF-8` LANG settings, ordinary runs passed all four cues; restricted runs exited nonzero on automatic Japanese only. The unrestricted fallback picked PingFangHK, not proof of Japanese typography. CoreText may still know about installed assets via system services. This simulation neither establishes clean-host behaviour nor changes the system language. Verify wrapping, shaping and language-specific forms on a clean Mac.

The new signed debug bundle contained 13 playback dylibs (13,727,168 bytes versus 15,927,376 previously), plus ONNX. The [specimen hashes](playback-private.json) describe **post-relocation, ad-hoc signed** playback files, not the raw prefix. No Homebrew, `/usr/local/` or test build root strings were found in those 13 files. In a disposable copy of the earlier app we exchanged the whole playback set, preserving ONNX and the executable code section. The original seal failed as expected; after ad-hoc signing, both apps passed strict signature and plist checks and the GPUI driver found Settings with the build prefixes moved away. Loader traces showed all 13 bundled dylibs without Homebrew fallback. A separate relocated test executable passed all eight player tests. Do not merge the two library layouts. For [offline candidate archives](candidate-packaging.md), select `macos-private` explicitly. The `macos` profile still requires the older 21-library specimen and its formulae. Developer ID, notarisation, Gatekeeper, independent hosts and qualified distribution review remain outstanding.
