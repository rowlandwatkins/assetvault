# Windows playback candidate — development only

This is an opt-in Linux to Windows x86-64 cross-build under evaluation. **Do not copy it into an installed application or use it for releases yet.** The manual Windows workflow now builds and tests this pinned candidate; the tag release workflow and published packages still use the [GPL-enabled shinchiro binary](distribution-review.md) until promotion. The working-tree updater recognises the split layout. The project licence has not changed.

The [toolchain review](windows-toolchain.md) traces the three compiler DLLs to signed Arch packages, build recipes and signed source releases. It also identifies additional winpthreads, FreeType and HarfBuzz notices. Keep that evidence separate from the application ZIP.

## Reproduce

Use a private, whitespace-free workspace. Install the x86_64-w64-mingw32 GCC/G++ toolchain including windres, binutils, Windows SDK headers and import libraries, plus native C/C++ compilers, make, NASM, Python 3.11+ with Jinja2, Meson, Ninja, pkg-config, curl and tar with xz, gzip and bzip2. The experiment used GCC 16.2.0 (POSIX threads, UCRT), Meson 1.12.1 and Ninja 1.13.2. The compiler runtime directory is distribution-specific. Use only libraries from the matching toolchain.

```sh
work=$(mktemp -d)
JOBS=8 bash scripts/build-playback.sh "$work/player" --windows
prefix="$work/player/runtime"
python3 scripts/playback-pe.py "$prefix/bin" "$work/dlls" \
  --toolchain /usr/x86_64-w64-mingw32/bin > "$work/imports.json"
export LIBMPV_LIB_DIR="$prefix/lib"
rustup run beta cargo test --locked --no-run --target x86_64-pc-windows-gnu
rustup run beta cargo build --locked --bin assetvault --target x86_64-pc-windows-gnu
```

`lib/libmpv.dll.a` is the import library. `bin/` is a build output directory, not a deployable package. Use the staged DLL directory for isolated tests only. `playback-pe.py` starts at `libmpv-2.dll`, follows declared PE imports, requires x64 images and the reviewed dependency set, and records per-file hashes, sizes and imports. It accepts only selected OS/API-set names, not arbitrary DLLs from PATH. Changed names or compiler runtimes require investigation. This is **not** validation of dynamically loaded modules, whole-application dependencies, delay imports, signatures or licensing. Hashes describe a local build, not reproducible release pins.

## Inputs and differences

- The [shared profile](playback-build.md) builds FFmpeg 9.1 and mpv 0.42.0 with GPL options disabled, plus software-only libplacebo 7.387.0. Windows uses Schannel, Win32 threads, WASAPI and DirectWrite. No shaderc or Vulkan Loader DLL. The libplacebo stubs still need **Vulkan-Headers** `vulkan-sdk-1.4.363.0` at compile time. The observed snapshot digest is pinned in [playback-mingw.sh](../scripts/playback-mingw.sh); review its header terms and provenance.
- The same script uses only the source URLs and hashes from [the source inventory](playback-macos.json) for dav1d 1.5.5, FreeType 2.15.0, FriBidi 1.0.18, HarfBuzz 15.2.0 and libass 0.17.5. No Mac binaries or formulae are inputs. Meson downloads are disabled; FreeType uses its internal zlib implementation. FFmpeg zlib is disabled here, so compressed container metadata and tracks need separate compatibility checks. This does not claim feature parity.
- The clean experiment produced 22,930,119 bytes (21.9 MiB) across 16 playback DLLs. This is not an application or download size. The set has 13 built DLLs (mpv, six FFmpeg, libplacebo, dav1d, libass, FreeType, HarfBuzz and FriBidi) and three compiler runtime DLLs (`libgcc_s_seh-1`, `libstdc++-6`, `libwinpthread-1`). Preserve exact source, build options, headers, bundled material and toolchain provenance; review GCC runtime exception terms, winpthreads, all component notices and corresponding-source obligations before considering distribution.

## Current reproducible candidate — 2026-12-22

Three fresh builds matched all 16 DLLs byte-for-byte: two offline builds at different path lengths and a clean pinned Arch container build. Each contains **22,930,631 bytes**, and the sorted comparison report SHA-256 is **`4e06dd205a89a0285b3114c698dfe5c57737281aa9475d20d78852f8695286c3`**, identical to the earlier reference. The Windows test executable also linked against the candidate; the local release build stopped only at the known Windows-only `fxc.exe` shader step.

The reusable [pinned playback workflow](../.github/workflows/windows-playback.yml) uses `archlinux:base-devel@sha256:754e5935939a70ad97ee24578ecab61bd0d04575d9d6ad0a4063bda57c825d36`, matching GCC/binutils/CRT/header/winpthreads packages, LLVM `dlltool`, and hash-pinned Python wheels in [playback-tools-requirements.txt](../scripts/playback-tools-requirements.txt). It compares the PE report with [windows-playback-lock.json](windows-playback-lock.json) and uploads the runtime, nine source archives and evidence. [windows-playback-build.json](windows-playback-build.json) records the image, tools, input hashes and verification scope. The manual [Windows workflow](../.github/workflows/windows.yml) consumes that artifact for native testing; this is not yet a release or native acceptance result.

## Windows rebuild comparison

The **earlier** 22,930,119-byte sample and a subsequent offline build had identical imports and sizes, but only the three copied compiler DLLs matched. The following observations explain why matching exports and sizes were insufficient:

1. For dav1d, libass, FreeType, FriBidi, HarfBuzz and libplacebo the differences disappeared when comparing in-memory copies without PE and export timestamps and the PE checksum. No binaries were edited for staging.
2. FFmpeg and mpv both embedded absolute build options. Their `.rdata` and `.text` sections differed, including address-dependent instructions. Use stable configure paths, `DESTDIR` and timestamp controls as described in [the reproducibility procedure](playback-build.md#check-header-isolation-and-compare-windows-rebuilds).
3. The first controlled builds still differed in libmpv alone. Only `video_mp_image.c.obj` and `video_filter_vf_format.c.obj` differed. `strings -el` revealed UTF-16 assertion paths to `runtime/include/libplacebo/utils/libav_internal.h`. Different path lengths shifted constants and references. A separate Meson machine file expands `@DIRNAME@` for GCC's `-ffile-prefix-map` without embedding the absolute option in mpv's configuration string. The resulting paths start at `./runtime/`.

With the revised recipe, the reference staged set is **22,930,631 bytes**. SHA-256 of the sorted JSON report from `playback-repro.py --compare` is `4e06dd205a89a0285b3114c698dfe5c57737281aa9475d20d78852f8695286c3`. This is a comparison value, **not an authenticity check or a new runtime pin**. The 13 rebuilt DLLs and three copied compiler runtimes retained the earlier import sets. The experiment used Linux x86-64, MinGW-w64 GCC 16.2.0, GNU ld 2.47.20260726, Meson 1.12.1, Ninja 1.13.2, NASM 3.02 and Python 3.14.10. Other hosts and toolchain versions have not been verified.

## Validation boundaries

The Windows GNU Rust application and test executable linked against the candidate. The clean run reported FFmpeg `LGPL version 2.1 or later` with `CONFIG_SCHANNEL 1`, and mpv `HAVE_GPL 0` and `HAVE_WASAPI 1`. Wine loader traces showed all 16 playback DLLs. Staging rejected missing, extra, linked and malformed DLLs and existing output. Eight `video::tests::` tests ran under Wine 10.9 with synthetic local clips: Y4M, H.264/MP4, VP9/WebM, contrast and scaling, controls and failure reporting. Wine lacked the Windows system `icuuc.dll` import `u_strlen` used by the application. A disposable test-only adapter implemented that single UTF-16 length operation via `wcslen`; it was not used to link Rust, is not part of the staged set and must **never** ship. These results are not native Windows or ICU verification.

On a disposable Windows host, run without any adapter or developer PATH. Use a native Windows checkout for the Rust tests: the fixtures use the compile-time repository path. Verify the actual loaded DLL paths, system ICU, certificate trust and hostname rejection, CDN redirects, audio output, mute, seeks, clip switching, cancellation and shutdown. The existing Python TLS harness uses a private CA file; do not assume Schannel honours it or weaken system validation to make the test pass. Feature flags and `Secur32` imports are not proof of secure runtime behaviour.

A future package change must coordinate both Windows workflows with `src/update/portable.rs` and `src/update/portable.ps1`. The [working-tree inventory](updates.md#windows-runtime-transition-working-tree-only) now accepts the exact 16-DLL set or a legacy package; partial layouts and split-to-legacy migrations are refused. The packaging regression checks the Rust list against the PE staging tool. The PowerShell helper reuses the Rust snapshots. Repeat the matrix on native Windows with locked DLLs, junctions, process exit timing, failed replacement, relaunch and rollback.

On Linux with PowerShell 7, run the portable suite including the opt-in helper test:

```sh
AV_TEST_PWSH=$(command -v pwsh) cargo test --locked --offline update::portable -- --include-ignored
```

The helper test uses disposable directories and stubs process creation. It runs by default on Windows using Windows PowerShell. The Linux run is not PowerShell 5.1 or a native filesystem test. Keep native Windows release verification and qualified redistribution review as release gates.
