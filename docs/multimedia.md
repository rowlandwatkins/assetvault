# Multimedia review packets

**Private review only. Do not publish these packets as notices or complete corresponding source.** They describe three specific experimental playback stacks and one Linux system-library dependency, not every file in AssetVault. They are not inputs to CI, signing, installation, or update distribution. The project MIT licence is independent of component terms. No packet grants redistribution rights.

## Inputs and use

[Policy and pins](multimedia.json) extend the playback source inventories and platform evidence. The collector reads only local inputs. Use Python 3.11+ and a checkout matching the evidence. The Linux profile also needs GNU `readelf`. Run `python3 scripts/test-multimedia.py` for offline regression tests. Use a separate private output directory outside the input trees. The output itself must not exist. Verification needs the **original inputs**, current reviewed scripts and enough temporary space for a second packet.

```sh
work=$(mktemp -d)
# The ordinary Linux executable dynamically imports the system player.
python3 scripts/multimedia.py --out "$work/linux" linux --runtime target/release/assetvault

# Mac: the 21-library software specimen's Frameworks directory (including ONNX),
# the 15-archive software cache, the 44-file bottle review, and three extra inputs.
python3 scripts/multimedia.py --out "$work/mac" macos --runtime "$FRAMEWORKS" \
  --archives "$SOFTWARE_ARCHIVES" --review "$BOTTLE_REVIEW" --extra "$MAC_EXTRA"

# Private Apple Silicon alternative: the separate 13-library signed specimen,
# nine shared upstream archives and unicode.txt; no bottle or toolchain review.
python3 scripts/multimedia.py --out "$work/mac-private" macos-private \
  --runtime "$PRIVATE_FRAMEWORKS" --archives "$WINDOWS_ARCHIVES" --extra "$MAC_EXTRA"

# Windows: playback-only DLL staging directory, the original PE report,
# the nine-archive Windows cache, 36-file toolchain review and compiler cache.
python3 scripts/multimedia.py --out "$work/win" windows --runtime "$DLLS" \
  --imports "$PE_REPORT" --archives "$WINDOWS_ARCHIVES" \
  --review "$TOOLCHAIN_REVIEW" --extra "$TOOLCHAIN_CACHE"

# Repeat any command with --verify before --out. Example:
python3 scripts/multimedia.py --verify --out "$work/linux" linux --runtime target/release/assetvault
```

Prepare source caches with `scripts/playback-review.py --software` or `--windows` as described in [playback review](playback-review.md) and [packaging](candidate-packaging.md). Generate the platform evidence with [the Mac bottle collector](macos-bottles.md) or [Windows toolchain collector](windows-toolchain.md). `MAC_EXTRA` contains `Vulkan-Headers.tar` from the Windows source cache (a shared upstream header archive, not Windows binaries), `gobject-introspection.tar.xz` from the bottle cache and `unicode.txt` (the same pinned Unicode License V3 text as the Windows review, available from the URL in the policy). Use the original `imports.json` from `scripts/playback-pe.py` without reformatting. The compiler cache supplies upstream GCC and MinGW-w64 sources, not Arch binary packages.

The [13-library Mac experiment](playback-private.md) uses the `macos-private` packet and the `--private-macos` build switch. The `macos` packet remains the original 21-library profile. The two signed inventories are not interchangeable. The private packet includes no Homebrew binaries or recipes; system framework, SDK, generated input and relinking obligations still require review.

## Interpreting the output

- `catalogue.json` records component roles, versions, library hashes, source members, notice references and open questions. `release_ready` is always false. A component may refer to its parent's archive, for example winpthreads inside MinGW-w64. The HarfBuzz archive contains generated tables, **not** every original Unicode input.
- `CANDIDATE_NOTICES.txt` is a UTF-8 review draft. It retains upstream alternatives for review rather than asserting that all apply. It includes a proposed FreeType credit. Header comments are selected as complete blocks, not copied as executable source. The draft is not merged into `THIRD_PARTY_NOTICES.txt`.
- `REVIEW-SOURCES.tar` (Mac and Windows only) retains original compressed source bytes, selected texts, recipes, configuration scripts, patches, instructions, evidence files and the two generated documents. Tar entries have fixed order and metadata. The archive is **not** an offline build script: existing experimental scripts fetch fresh sources, and SDKs, toolchains, build environments, generated inputs and some headers still require reconciliation. The script does not execute archived material. Source archives may contain upstream test data or generated files and need their own redistribution review.
- Linux records the system `libmpv.so.2` import and executable digest, not the installed distribution's package versions. It emits no source tar or purported original-code licence for a library not shipped in this profile. Check final package contents and target distribution separately.
- `SHA256SUMS` is generated last. Discard incomplete outputs. Verification regenerates the expected packet and compares the exact file inventory and digests; simply replacing a packet's own checksums cannot make a changed packet pass. No signature is created. The pinned evidence indexes protect selected inputs from accidental substitutions; do not refresh pins just to accept a failed comparison.

## Offline rebuild and replacement rehearsal

See [build instructions](playback-build.md#rebuild-from-a-verified-review-packet). We rebuilt from unpacked review sources with updated offline recipes and network access denied during compilation. The hosts already had development tools and dependencies. This demonstrates replacement on provisioned development systems, **not** an independent clean-host build, bit reproducibility or a recipient-ready source offer. The packet describes the original samples, not the newly built binaries. Keep historical pins and re-inventory new binaries separately.

- **Linux:** used the three common sources from the Mac packet, not a new Linux distribution profile. With process-local `LD_LIBRARY_PATH` pointing at `player/runtime/lib`, `ldd` resolved all eight rebuilt libraries for copies of the debug app and test executable. Eight video tests and four loopback TLS checks passed (null audio). The GPUI driver found Settings under Xvfb. The normal Linux package still uses system libmpv.
- **Mac:** build a fresh experimental bundle from a matching checkout using `ASSETVAULT_PLAYBACK_PREFIX="$work/player/runtime" bash build-app.sh debug`. Use its relocated and individually signed dylibs, not raw libraries with build-directory install names. In a `ditto` copy of the earlier **ad-hoc debug** app, replace only the same-named libmpv, libplacebo and six FFmpeg libraries in `Contents/Frameworks`. Never edit a live or installed app. The old bundle seal failed as expected. After `codesign --force --sign - "$copy"` and `codesign --verify --deep --strict "$copy"`, the executable's `__TEXT,__text` dump matched the original. Both test bundles launched with the build prefix moved away. Loader traces showed 21 bundled playback libraries and no Homebrew fallback. The original still verified. Eight native player tests and four loopback checks with CoreAudio passed against the prefix before relocation. This does not test Developer ID, notarisation, hardened runtime or Gatekeeper.
- **Windows:** use `python3 scripts/playback-pe.py "$work/player/runtime/bin" "$work/dlls" --toolchain /usr/x86_64-w64-mingw32/bin > "$work/imports.json"`. Compare the exact import graph before substituting the complete DLL set in a private copy. All 16 DLL lengths and import sets matched the earlier sample. The 13 rebuilt DLL hashes differed; the three installed compiler runtimes matched. We verified all 32 files of a reconstructed core layout with the earlier executable and new runtime. Application and test cross-builds succeeded. Wine 10.9 lacked `icuuc.dll`; only with a temporary test-only adapter did all eight video tests pass, with all 16 replacement DLLs observed. No native Windows app launch claim. Never include that adapter in the package.

**Original implicit build inputs (before isolation):** inspect `ninja -C "$work/player/plbuild" -t deps` and the equivalent for `mpbuild`. The Mac used Homebrew Vulkan-Headers 1.4.363.0 in both. Linux libplacebo used `/usr/include` revision 363 but mpv also read `/usr/local/include` revision 321. The Windows libplacebo build read the supplied Vulkan-Headers tree. Software-only rendering does not eliminate header dependencies. The original Linux libplacebo build also read `/usr/local/include/vulkan` alongside `/usr/include/vk_video`. These observations are about earlier builds, not the reviewed origin of every binary.

## Isolated header and repeat-build checks

Current review packets include the same pinned SDK header archive, three accompanying licence texts and `scripts/playback-repro.py`. The extra Mac component is an input to **new rebuilds**, not a retrospective source attribution for the original dylibs. The sampled binary pins and the updater inventory have not changed. The original Mac profile has 19 components, 17 source archives and 31 candidate notice entries; Windows has 14, 11 and 29 respectively. The private Mac alternative uses nine upstream archives plus a separate Unicode licence input.

See the [rebuild checks](playback-build.md#check-header-isolation-and-compare-windows-rebuilds). Linux, Apple Silicon and MinGW recorded the same 15 Vulkan headers in each of libplacebo and mpv. The sorted report SHA-256 is `864dd3fcdd829fc2ba96e72000ae28728593442295cc81e8bed470d30d3680d1`. The header bytes matched the verified SDK archive. The guard rejected the earlier mixed Linux dependency trace. No `fast_float` paths appeared in these Ninja records. This does not rule out other vendor inputs or audit FFmpeg, host libraries, all generated sources or link maps. Linux still uses development headers such as ALSA, PulseAudio and libass, macOS uses the Apple SDK and Homebrew libass, and MinGW uses the installed CRT/SDK headers. Check those separately.

The [native comparison](playback-build.md#native-build-comparison) now checks all eight private payloads and their relative aliases per host. The [Windows comparison](playback-windows.md#windows-rebuild-comparison) checks the staged DLLs. These comparisons concern revised recipes only. Do not substitute the results into the historical specimen inventories or promote them to a release.

The native replacement rehearsal was repeated with the relative-ID Mac build. After transferring eight relocated libraries into a disposable copy of the earlier 21-library debug bundle, the original seal failed as expected. The re-signed copy retained the original executable's code-section hash. The new bundle and the replaced copy passed strict signature and plist checks, launched with their build prefixes moved away, and loaded all 21 playback libraries from `Contents/Frameworks`. The GPUI driver found Settings in both. A separate, re-signed test executable linked to a copy of those relocated Frameworks passed all eight player tests with all 21 libraries loaded locally and no Homebrew fallback. This establishes local debug replacement, not permission or ability to replace code in a future notarised release.

## Release gate

Confirm actual CI file inventories and compile/link maps, platform configuration and dependencies (including possible fast_float and Vulkan headers, compiler runtime objects, CRT, Unicode and other generated tables). Preserve all required source modifications and recipient build/relink instructions; prove the delivery method works independently. Resolve notice choices, source and patent obligations with qualified review. Check native advisories and clean-host functionality. This process does not cover the rest of the Rust dependency graph, models, ONNX Runtime, UI resources, screenshots or the default GPL-enabled playback packages.
