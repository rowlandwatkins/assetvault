# Playback distribution experiment

**Recommendation: develop the smaller shared-library build as an opt-in macOS candidate. Do not switch the release workflow yet.** The experiment retains the existing libmpv player and GPUI canvas. It does not depend on AssetVault's project licence. New releases are being prepared under GPL-3.0-or-later. It is not legal clearance, and no GPL release has been tagged. See the [distribution review](distribution-review.md).

For the separate **13-library Apple Silicon alternative** with private dav1d, FreeType, FriBidi, HarfBuzz and libass, use the [private Mac instructions](playback-private.md) and its own review packet. The native Mac instructions below retain the 21-library comparison profile.

See the [Mac source and notice inventory](playback-review.md) for the observed library versions, source archive checks, review commands and remaining distribution gaps.

## Why this configuration

AssetVault uses libmpv's software render API, `bgr0` frames, a 960 px longest edge, software decoding and mpv audio output. It supplies its own controls and does not need the mpv CLI, OpenGL window, scripting engines or encoding. H.264 decoding does not need the x264 encoder. Similarly, the HEVC decoder does not need x265.

[`scripts/build-playback.sh`](../scripts/build-playback.sh) builds pinned upstream libplacebo 7.387.0, FFmpeg 9.1 and mpv 0.42.0 sources under a new, user-owned directory. SHA-256 values are in the script. The FFmpeg release signature was also checked against the publisher's `ffmpeg-devel.asc` key during review (fingerprint `FCF986EA15E6E293A5644F10B4322F04D67658D8`); the script itself checks hashes, not signatures. The mpv tarball is pinned by observed digest, not independently signed here. Retain exact source archives, provenance and build records if distributing.

- FFmpeg: shared libraries, GPL/version3/nonfree disabled, no programs, encoders or muxers. Explicit MOV/MP4, Matroska/WebM and Y4M demuxers. Includes H.264, HEVC, VP8/9, dav1d AV1 and selected audio decoders. File and HTTP(S) protocols, GnuTLS on Linux and Secure Transport on macOS. No HLS/DASH profile. This is not a general media player replacement.
- mpv: `-Dgpl=false`, shared libmpv, CLI, OpenGL, Lua, JavaScript and C plugins disabled. CoreAudio on Mac; ALSA and PulseAudio on Linux. `-Dgl=disabled` matters even when automatic features are disabled. libass and libplacebo are still mandatory dependencies.
- With scripting compiled out, mpv can return `MPV_ERROR_OPTION_NOT_FOUND` for `load-scripts` and `osc`. The player accepts only that result for those two options. On scripting-enabled builds it continues to set both to `no`. Other failures are fatal to the player, including failure to disable user configuration.

## Rebuild from a verified review packet

Use only a trusted, independently verified [review packet](multimedia.md). These are build scripts, not inert data. Start in a fresh directory on a provisioned host; keep the original packet read-only. Install the prerequisites below first (for Windows see `docs/playback-windows.md`). Run **one** recipe from the unpacked packet root:

```sh
work=$(mktemp -d)
mkdir "$work/input"
tar -xf "$PACKET/REVIEW-SOURCES.tar" -C "$work/input"
cd "$work/input"
# Mac packet: native Apple Silicon or a Linux development experiment.
JOBS=6 bash scripts/build-playback.sh "$work/player" --offline sources
# OR Windows packet: Linux x86-64 + MinGW-w64.
JOBS=6 bash scripts/build-playback.sh "$work/player" --windows --offline sources
```

`--offline` resolves the source directory before changing directories, copies regular archives by the packet's filename, checks each pinned SHA-256 before unpacking and disallows Meson downloads. A missing, linked or corrupt archive fails without fallback. Discard incomplete scratch builds; never reuse the output path. Without `--offline` the historical HTTPS download path remains available. Neither the shell nor Meson is a sandbox. To check network independence we ran the builds under `unshare -Urn` on Linux and `sandbox-exec -p '(version 1)(allow default)(deny network*)'` on the Mac, after provisioning tools. Those facilities are host-dependent. Run loopback tests **outside** the network restriction.

Native builds consume the three private upstream archives plus Vulkan-Headers (`vulkan-sdk-1.4.363.0`); Mac also applies the CoreAudio patch. Older Mac review packets lack the headers: use a newly verified packet, not an older archive mixed with a newer script. They do not build the Homebrew or Linux system dependencies from source. Cross-builds consume nine archives including Vulkan-Headers and use an installed compiler, its runtime DLLs, CRT and headers, not a compiler bootstrapped from the GCC and MinGW archives. The packet does not contain a full AssetVault checkout, Rust toolchain, SDK, package manager or all host inputs.

## Check header isolation and compare Windows rebuilds

The build places the verified Vulkan-Headers tree under libplacebo and adds it to both Meson compile commands. After compilation `scripts/playback-repro.py --headers` inspects Ninja's C/C++ dependency records in `plbuild` and `mpbuild`. It checks paths against the private include tree and the sorted content report against a reviewed digest. `vulkan-headers.json` should list the same 15 `vulkan/` and `vk_video/` headers per target. If this changes, inspect the dependencies and compare the files to the pinned upstream archive, not just to each other. This check is scoped to those headers, not all system and SDK inputs.

For the **Windows** packet on Linux, with the same tools and clean environment, from the extracted packet root:

```sh
base=$(mktemp -d)
for build in first different-length; do
    bash scripts/build-playback.sh "$base/$build" --windows --offline sources || exit 1
    python3 scripts/playback-pe.py "$base/$build/runtime/bin" "$base/$build-dlls" \
        > "$base/$build.json" || exit 1
done
python3 scripts/playback-repro.py --compare "$base/first-dlls" "$base/different-length-dlls" \
    > "$base/compared.json" && cmp "$base/first.json" "$base/compared.json" && \
    cmp "$base/different-length.json" "$base/compared.json"
```

The comparison takes fresh, independently staged files, not two reports. It rejects missing, extra, redirected, shared or changed DLLs. Keep all build outputs private. Normalisation uses `LC_ALL=C`, `TZ=UTC` and `SOURCE_DATE_EPOCH=1767225600` (2026-01-01 UTC, a fixed build input, **not** a release date). MinGW uses `--no-insert-timestamp`, a local relative cross-file name and a logical `/runtime` prefix for FFmpeg and mpv. `DESTDIR` stages the installation under the scratch root. Only staged `.pc` development paths are relocated; the comparison uses unmodified binaries. Native builds now also use a stable logical prefix (see below). Compiler runtimes are copied, not rebuilt. The comparison does not cover import libraries, application packages, other compiler versions or a trusted publisher signature.

## Native build comparison

From a freshly unpacked, verified Mac review packet on a provisioned native host:

```sh
base=$(mktemp -d)
for name in short second-longer-prefix; do
    bash scripts/build-playback.sh "$base/$name" --offline sources || exit 1
done
case $(uname -s) in Darwin) profile=--macos ;; Linux) profile=--linux ;; *) exit 1 ;; esac
python3 scripts/playback-repro.py "$profile" "$base/short/runtime/lib" \
    "$base/second-longer-prefix/runtime/lib" > "$base/native.json" || exit 1
```

The comparison checks **all bytes** of the eight installed libraries and the relative alias layout. It rejects extra files, redirected payloads, shared file identities, incorrect alias targets and profile mismatches. The `pkgconfig` directory is expected but its contents are intentionally excluded: development paths point at the actual build. The comparison is for private prefixes, not application bundles, host dependencies, arbitrary toolchains or release signatures.

Earlier native controls matched only one complete ELF library and no complete dylibs. FFmpeg and mpv recorded the installation prefix. Both now install under a logical `/runtime` with `DESTDIR` set to the fresh working directory, never to the system root. Native compiler flags map the working directory to `.`. The Vulkan include and prefix map must be supplied together: explicit Meson `c_args` overrode `CFLAGS` in an intermediate build and exposed the absolute libplacebo assertion path in Linux mpv.

For both native targets, the intermediate mpv link command also carried a scratch-directory search path. Even with identical objects, the string length affected the ELF layout and build ID or the Mach-O section offsets and UUID before Meson removed it at install. The `--prepare-link` step removes just that scratch flag from the generated Ninja file before linking, rejecting a missing or ambiguous match. Recheck this assumption when changing Meson or linker versions.

On Apple Silicon the private libraries use `@loader_path` for sibling references. FFmpeg reserves header space for later relocation. The Meson libraries get relative IDs and are ad-hoc signed after ID adjustment. The application bundler separately resolves the ABI aliases to complete filenames under `@executable_path/../Frameworks` and signs the resulting copies. Never install the private raw dylibs into an existing app.

### Observed results (provisioned development machines only)

| Target | Matching payloads / aliases | Payload bytes | SHA-256 of comparison JSON |
|---|---|---:|---|
| Linux x86-64, GCC 16.2.1 | 8 / 15 | 14,754,648 | `2da8f359ca6d957b5e9345e1e4615ac6ba6a00f1b9fd2681a288f0140ec8f2fb` |
| Apple Silicon, Xcode 27.2 (27B52), Apple clang 21 | 8 / 14 | 9,826,752 | `3007e15511ec98b3b1d4af76cf50bed413cf4a886f435f880df38c660cc1e50b` |

Both pairs used Meson 1.12.1 and Ninja 1.13.2 with network access denied during compilation. The comparison includes the Mac libraries' ad-hoc signatures. Strict signature checks passed and separate scratch copies also matched after removing the signatures. Do not strip signatures on a live installation. These results do not cover other build hosts, the Homebrew libraries, the system Linux stack, the application, Developer ID signing or notarisation. The digests document the observed runs, not trusted binary pins.

## Reproduce without installing

Use a native Linux x86-64 or Apple Silicon development host with the normal AssetVault build prerequisites. Also install C and C++ toolchains (including floating-point `std::from_chars` support or compatible fast_float headers), make, pkg-config, Meson (≥1.3), Ninja, Python 3 with Jinja2, curl, tar with xz, bzip2 and gzip support, zlib, libass and dav1d development files. Mac testing used Meson 1.12.1, Ninja 1.13.2, Jinja2 3.1.6 and MarkupSafe 3.0.4 in a private venv. Linux additionally needs NASM, GnuTLS, ALSA and PulseAudio development packages. Mac needs Xcode command-line tools. Use a private workspace without spaces. Never point a release job or a live application at the scratch libraries.

```sh
work=$(mktemp -d)
mkdir "$work/home"
JOBS=6 bash scripts/build-playback.sh "$work/player"
lib="$work/player/runtime/lib"
# Use the ordinary build only to obtain the test executable. Override library
# resolution for the test process alone, not Cargo or a desktop session.
test_bin=$(cargo test --locked --no-run --message-format=json | python3 -c '
import json, sys
for line in sys.stdin:
    entry = json.loads(line)
    if entry.get("executable") and entry["target"]["name"] == "assetvault":
        print(entry["executable"])
')
case $(uname -s) in
  Linux)
    LD_LIBRARY_PATH="$lib" ldd "$test_bin"
    HOME="$work/home" LD_LIBRARY_PATH="$lib" "$test_bin" video::tests:: ;;
  Darwin)
    HOME="$work/home" DYLD_PRINT_LIBRARIES=1 DYLD_LIBRARY_PATH="$lib" \
      "$test_bin" video::tests:: 2>"$work/loaded"
    grep -E 'libmpv|libplacebo|libav(codec|format|filter|util)|libsw(scale|resample)' "$work/loaded" ;;
esac
```

Check **every** libmpv, libplacebo and FFmpeg path against the private prefix. A passing test with the host FFmpeg is not evidence for this profile. Keep the prefix in place for the test. The build script checks selected configuration macros and pkg-config prefixes; it does not pin the compiler, OS frameworks or transitive dependencies, or guarantee bit-for-bit reproducibility. Remove the private workspace when done.

## Software-only libplacebo candidate

mpv still requires libplacebo. The opt-in script now builds it privately with GPU backends, shaderc, glslang, Little CMS and other optional features disabled. Meson warns that this configuration is unsuitable for most graphics work. It is scoped to AssetVault's software renderer, not a replacement for system libplacebo or a GPU player. The script checks generated feature macros and pkg-config prefixes. Mac packaging checks eight private build UUIDs and rejects non-system dependencies of libplacebo.

The new Apple Silicon debug bundle contains **21 playback dylibs, 15,927,376 bytes** excluding ONNX Runtime. The previous complete experiment had 24 (25,016,192 bytes). The difference is 9,088,816 bytes (36.3%), not a download-size measurement. The new libplacebo links only libSystem and libc++ on Mac. The restored core archive passed strict deep ad-hoc verification and launched under the GPUI driver with no Homebrew or scratch runtime loads observed. See the [updated inventory](playback-review.md) for both specimens.

Eight player tests passed against both normal and reduced libraries on Linux and Apple Silicon, including 1280×720 to 960×540 black/white contrast scaling. Loopback TLS trust, hostname rejection, same-host redirect and silent AAC tests passed again, including Mac CoreAudio. This does not establish full colour fidelity, HDR, ICC profile handling, audible synchronisation or clean-host operation. Review these before switching releases.

## Earlier experiment and limits

- On Linux and Apple Silicon, the actual AssetVault video tests passed with both normal and scratch libraries. Three consecutive runs per host against the earlier profile's output passed. Dynamic loader output confirmed the scratch libmpv and FFmpeg. Tests cover a generated Y4M clip and synthetic portrait H.264/MP4 and VP9/WebM clips. They check rendered pixel values, not just nonzero alpha. No remote catalogue, personal files or real model downloads were used.
- A disposable Mac test executable was also relinked by changing its libmpv install name, processed with `dylibbundler`, deduplicated as in `build-app.sh` and ad-hoc signed. The first attempt omitted the duplicate `LC_RPATH` cleanup and dyld aborted. With that existing step retained, all five player tests passed **without** a library override. Loader output showed the bundled libraries. The resulting playback closure contained 24 dylibs (25,015,920 bytes), versus 50 (65,623,664 bytes) in the inspected Homebrew-based bundle, excluding ONNX Runtime from both. No x264 or x265 dylibs were present. These are uncompressed library sizes, not download sizes or a signed release app test.
- Both builds reported `LGPL version 2.1 or later` for FFmpeg and `HAVE_GPL 0` for mpv. The [mpv copyright file](https://github.com/mpv-player/mpv/blob/v0.42.0/Copyright) explicitly warns that the option alone is not a licence grant. Review compiled sources, linked libraries (including libplacebo, libass, shader and font dependencies), notices, exact corresponding source, modification/relinking rights and codec patent requirements independently. Do not ship the entire scratch prefix. The full release is still on hold.
- Next: test a clean Mac, audible sound and sync, rapid switching in the Gallery, public CDN redirects, expected formats, and a real signed update on disposable installs. Keep Linux system packages and Windows runtime decisions separate. The [Windows cross-build](playback-windows.md) has separate TLS, audio, dependency and installer checks still to complete on Windows.

## Complete application and network checks

On macOS use the same workspace as above, with the ordinary app build prerequisites installed. The optional prefix redirects **only the bundle copy** of the executable to the experimental player. Cargo still links against the normal development library. The script prints a new `target/playback.XXXXXXXX/AssetVault.app` path. Do not set this variable in release CI.

```sh
ASSETVAULT_PLAYBACK_PREFIX="$work/player/runtime" bash build-app.sh debug
python3 scripts/test-playback.py "$lib/libmpv.2.dylib" --audio coreaudio
# Linux equivalent (null audio sink):
LD_LIBRARY_PATH="$lib" python3 scripts/test-playback.py "$lib/libmpv.so.2"
```

- The original stripped Mac build passed silent video tests but failed eager loading with unresolved `cfstr_from_cstr` and `cfstr_get_cstr`. Enabling Cocoa pulled in clipboard code requiring an absent Swift header. The [local Meson patch](../scripts/mpv-0.42.0-coreaudio.patch) adds upstream `osdep/utils-mac.c` for CoreAudio without Cocoa. Include this patch with corresponding sources. The Mac experiment reconfigured the existing scratch build after applying it. Both build and packaging now reject flat-namespace lookups in libmpv; the faulty build was rejected by the packaging check.
- The first patched debug app included 24 playback dylibs plus ONNX Runtime. The packager compared seven Mach-O UUIDs with the scratch build, checked load commands and removed non-bundle search paths. Full and core-restored copies passed strict deep ad-hoc signature verification. After `ditto` ZIP extraction and restoration of both omitted tag models, an isolated GPUI launch found Settings and dyld reported bundled playback libraries, no Homebrew or scratch runtime loads. This host still has Homebrew installed. This was not a notarised build, a clean-host test or an updater installation.
- The loopback test requires OpenSSL 3 and a separate FFmpeg encoder. It generates a short H.264 clip with silent 48 kHz AAC and a temporary test CA, without modifying system trust. Linux and Mac rejected untrusted and hostname-mismatched certificates before HTTP, and played the trusted clip both directly and via a same-host HTTPS redirect. Mac additionally confirmed the CoreAudio output property and advancing playback. Secure Transport needs FFmpeg file access for a custom test CA; only the loopback harness supplies that option. No change to the production player’s remote protocol settings. This exercises the scratch runtime, not the Gallery or its URL validation.
- Seven Rust player tests passed with both normal and experimental libraries on both platforms, including pause, mute, seek, unmute, resume and missing-file reporting. All queued mpv events are now inspected for load errors instead of discarding events behind the first.

## Synthetic fixtures

`tests/fixtures/playback/red.mp4` and `red.webm` contain only a red rectangle. To regenerate using a separate development FFmpeg with encoders (not shipped):

```sh
cd tests/fixtures/playback
for pair in 'libx264 mp4' 'libvpx-vp9 webm'; do
    set -- $pair
    ffmpeg -f lavfi -i color=c=red:s=48x64:r=10:d=1 -c:v "$1" -threads 1 \
      -an -pix_fmt yuv420p -map_metadata -1 -fflags +bitexact -flags:v +bitexact "red.$2"
done
```
