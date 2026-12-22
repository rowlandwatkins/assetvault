# AssetVault v0.5.3 distribution review

> **Current status:** see the [2026-12-22 distribution review](distribution-review-2026-12-22.md). It records maintainer acceptance of the manual gates, exact current artifact inventories and a **HOLD/no-publish AppImage** result. This older document is retained as historical evidence; its scope and dependency counts are stale.

**Hold public binary distribution pending review.** This is an engineering inventory, not legal clearance. The repository's [MIT licence](../LICENSE) covers AssetVault's own code. It does not relicense the bundled components. Do not change the project licence or advertise the complete binaries as MIT-only on the basis of this inventory.

Scope: working tree based on `1e9823e` (still 0.5.2), Linux build environment, local Apple Silicon release bundle, and `.github/workflows/release.yml`. Windows checks cover upstream runtime archives and packaging code, not execution of an AssetVault release on Windows. Recheck the exact CI artefacts before tagging.

## RustSec audit — dependency fixes under review

**Current working tree:** `zip` 9.10.0, `ed25519-dalek` 3.0.0 and `curve25519-dalek` 5.1.0. Lockfile SHA-256 `ab06fbf3ae924b6c08d0ed86d2c9ca6480079632c32929fd260c23c5e8c7925f`. `cargo-audit` 0.23.0 with the same 1,663-advisory database (HEAD rechecked), registry yank checks enabled and no ignored advisories returned **exit 0: 918 packages, zero vulnerability matches, seven unmaintained warnings**. This covers the Rust lockfile, not the native runtime or bundled models. Rerun before release.

Regression tests verify the published 0.5.2 signature using the existing trusted key, reject modified bytes, read stored and deflated 3MF model parts by index, and exercise the Windows ZIP extraction helper with synthetic nested files and a truncated archive. These tests are not a native Windows install or signed end-to-end upgrade.

### Baseline findings before the dependency changes

`cargo-audit` 0.23.0 scanned the full 927-package lockfile (SHA-256 `6b7245e5d0da36120bde1029762d403d6a1f93e695a6542efcfcaf3a3440548a`) against 1,663 RustSec advisories at [database revision c5d0516](https://github.com/RustSec/advisory-db/tree/c5d0516f42507460e57f18636b3dccc07e4344cb), dated 2026-12-19. **Exit 1: seven vulnerability records across two package versions**, not seven demonstrated application vulnerabilities. No advisories were suppressed. The scan used `--db <local-clone> --no-fetch --no-yanked` with a fresh shallow clone. Separately, the local Cargo sparse-index cache matched all 926 registry checksums and flagged none as yanked. That cache is not a fresh registry-wide check. Run a normal `cargo audit` including yanked packages again on a connected release builder.

| Previous package | Findings and usage | Original recommendation |
| --- | --- | --- |
| `curve25519-dalek` 4.1.3 | [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html), via `ed25519-dalek` 2.2.0 in update manifest verification. The advisory is backend-specific; a lockfile match does not establish use of the affected backend. | Move to a supported verifier release resolving `curve25519-dalek` ≥5.1.0. The registry lists `ed25519-dalek` 3.0.0 with a compatible dependency range. Check the resolved lock and test acceptance of valid manifests and rejection of altered manifests without changing the trusted key or signature format. |
| `zip` 3.0.0 | [0367](https://rustsec.org/advisories/RUSTSEC-2026-0367.html), [0368](https://rustsec.org/advisories/RUSTSEC-2026-0368.html), [0369](https://rustsec.org/advisories/RUSTSEC-2026-0369.html), [0429](https://rustsec.org/advisories/RUSTSEC-2026-0429.html) involve extraction. `src/update.rs` calls `ZipArchive::extract` on Windows after the signed-manifest download checks; the inventory check is **after** extraction. Some findings concern Unix permissions. `src/media/mesh.rs` reads entries for 3MF, not filesystem extraction. [0545](https://rustsec.org/advisories/RUSTSEC-2026-0545.html) concerns AES, not enabled here; [0548](https://rustsec.org/advisories/RUSTSEC-2026-0548.html) concerns the stream reader, not used here. | Upgrade to a reviewed release ≥9.0.5 covering all six advisories. The registry lists 9.10.0 with `deflate-flate2`. Recheck feature selection, ordinary 3MF loading and disposable Windows full/core extraction. Do not treat signature checks as a replacement for safe extraction. |

**Separate unmaintained warnings:** `chrono` 0.4.46 (2026-0543), `instant` 0.1.13 (2024-0384), `paste` 1.0.15 (2024-0436), `ttf-parser` 0.25.1 (2026-0192), `zbus_names` 4.3.5 (2026-0371), `zvariant` 5.15.1 (2026-0370) and `zvariant_derive` 5.15.1 (2026-0372). Track upstream migrations separately; do not count these as seven more vulnerability findings.

```sh
cargo install cargo-audit --locked   # if not installed
cargo audit
cargo tree --locked -i curve25519-dalek
cargo tree --locked -e features -i zip
```

## Native libraries — release decision required

**Alternative under review:** The [Mac source and notice review](playback-review.md) maps the reduced software profile to 21 playback libraries from 15 projects. The original 24-library comparison included three additional shaderc resources. The [Homebrew bottle comparison](macos-bottles.md) matched all 12 formulae and 13 main code sections, recovered the GLib patch and checked its additional gobject-introspection resource. These are verified inputs, not complete corresponding source. The [playback build experiment](playback-build.md) uses upstream mpv and FFmpeg with their GPL build options off. Linux and Apple Silicon frame, control and HTTPS tests passed. Include the [CoreAudio Meson patch](../scripts/mpv-0.42.0-coreaudio.patch) and build instructions in any corresponding-source delivery for this candidate. The Mac isolated playback library set shrank from 50 to 24 and then 21 dylibs, excluding ONNX Runtime. This is not yet the release configuration or a completed licence review. The observations below describe the default packages.

- **macOS:** The inspected bundle contains 51 dylibs in `Contents/Frameworks`. `otool -L` shows `MacOS/assetvault` → `libmpv.2.dylib` → `libavcodec.63.24.100.dylib`. The bundled codec library itself contains `libavcodec license: GPL version 3 or later`, `--enable-gpl`, `--enable-version3`, `--enable-libx264` and `--enable-libx265`. This is stronger evidence than the package manager's default licence metadata. The local Homebrew formula reports mpv 0.42.0, and the codec build identifies FFmpeg 9.1_1. The release workflow installs current Homebrew formulae; a CI build may differ. The original bundle omitted the project licence. The revised build now includes `LICENSE` and `THIRD_PARTY_NOTICES.txt` under `Contents/Resources` before signing. Playback library obligations are still outstanding.
- **Windows:** The workflow copies `libmpv-2.dll` from the shinchiro build `mpv-dev-x86_64-20261210-git-afd386480c.7z`. After archive verification the DLL itself hashed to `0cdea144d82472c0fa7b74e6184d30cbea123d2bcad9f4f8dec9bded4fccb62a` (SHA-256). `strings` shows `mpv v0.42.0-269-gafd386480` and `gpl` in `List of enabled features:` alongside `ffmpeg`, `libplacebo`, `rubberband` and `wasapi`. This is direct evidence of a GPL-enabled mpv build, not an FFmpeg configuration report. `x86_64-w64-mingw32-objdump -p` showed a `vulkan-1.dll` import, not separate FFmpeg DLLs; import listings cannot enumerate embedded code. Obtain the full build options, linked components, exact sources, patches, build scripts and notices. The inspected mpv development archive contained headers, an import library and a DLL, not a complete licence collection. Both Windows workflows now call `scripts/fetch-windows-runtime.ps1` to check the two archive digests before extracting either one. A matching digest identifies the selected bytes, not their licensing.
- **Linux:** The portable archive expects system libmpv rather than shipping the Mac library set. The local release binary has a `NEEDED` entry for `libmpv.so.2`. Confirm the extracted CI binary and supported distributions' libmpv builds. Review linking obligations separately; absence from the tarball is not a licence determination.
- **ONNX Runtime 1.32.0:** `scripts/fetch-ort.sh` checks archive and extracted library SHA-256, including cached libraries. Move an unexpected cache file aside before retrying. The Windows helper selects the exact runtime DLL path from a verified archive. Licence and third-party notices are included offline.

**Windows alternative:** The [experimental x64 cross-build](playback-windows.md) linked the application and its Rust test target. It stages 13 built DLLs plus three MinGW runtimes. The [toolchain review](windows-toolchain.md) reconciled the three DLLs with signed packages, four build recipes and both original source releases. It found a separate winpthreads licence missing from the installed package notice directory, embedded FreeType zlib and Unicode-derived HarfBuzz tables. Review GCC exception coverage, the complete CRT and file-specific notices, generated files and Vulkan SDK headers separately. This does not change the shinchiro package or establish binary distribution rights.

**Packaging evidence:** The [offline rehearsal](candidate-packaging.md) verified all six local candidate archives. It keeps the Mac and Windows original source subsets and candidate texts outside the applications. The separate [multimedia packet generator](multimedia.md) now adds signed-source provenance evidence for GCC and MinGW-w64 to the nine Windows upstream archives, and gobject-introspection to the 15 Mac archives. The packets include candidate credits, not approved terms or complete corresponding source. Linux records the system libmpv dependency separately. None clears the release hold.

**Decision:** Review the combined work and corresponding-source requirements for each distributed binary with a qualified reviewer. For a GPL-compatible distribution, prepare the applicable licence texts and a compliant way for recipients to obtain the exact corresponding sources, changes and build instructions, including dependencies as required. If those terms do not fit, select and verify a different playback build or omit playback from that distribution. Changing a README label, dynamic linking alone, or merely adding a list of projects does not settle this. See [FFmpeg legal guidance](https://ffmpeg.org/legal.html), [mpv copyright](https://github.com/mpv-player/mpv/blob/master/Copyright) and [GPLv3](https://www.gnu.org/licenses/gpl-3.0.html).

## Rust inventory

From the project root with Python 3.11+ and dependencies cached (`cargo fetch --locked` on a connected builder):

```sh
python3 scripts/dependency-inventory.py > /tmp/assetvault-dependencies.json
```

The script uses `cargo metadata --offline --locked` for each release target and emits package versions, registry sources, lockfile checksums, declared licence expressions and candidate notice filenames. It does not copy texts or decide which terms apply. Keep the output with the release evidence, outside the portable install root. Cargo metadata includes build and test dependencies and is not a binary bill of materials.

| Scope | Distinct dependencies excluding AssetVault |
| --- | ---: |
| Linux x86-64 | 722 |
| Apple Silicon | 623 |
| Windows x86-64 GNU | 617 |
| Union of these target graphs | 839 |
| Complete lockfile, including other targets | 917 |

All 839 graph entries have licence metadata and a lock checksum. 67 lack an obvious root-level notice file by filename heuristic; inspect nested files and upstream releases. This is not a count of violations. Review `libmpv-sys` 3.1.0 (LGPL-2.1, distinct from the native runtime), `option-ext` (MPL-2.0), `cbindgen` (MPL-2.0; distinguish build tooling), Unicode data and `webpki-roots` (CDLA-Permissive-2.0). Retain copyright notices for permissive dependencies as applicable. Check vendored C/C++ sources separately.

## Verified inputs and notice generation

Checked SHA-256 of the downloaded archives against GitHub release asset `digest` values for [shinchiro 20261210](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210) and [Microsoft ONNX Runtime 1.32.0](https://github.com/microsoft/onnxruntime/releases/tag/v1.32.0). Recheck publisher metadata and independently hash every replacement when updating pins.

| Windows input | SHA-256 |
| --- | --- |
| `mpv-dev-x86_64-20261210-git-afd386480c.7z` | `9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5` |
| `onnxruntime-win-x64-1.32.0.zip` | `aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127` |

`assets/notices/onnxruntime-*` are the Linux release's `LICENSE` and `ThirdPartyNotices.txt`, identical to macOS and matching Windows after CRLF normalisation. `assets/notices/LUCIDE.txt` is `LICENSE-LUCIDE` from the locked `gpui-kit-assets` 1.0.0 crate. Refresh these files with version changes. `python3 scripts/package-notices.py <empty-staging-directory>` combines these sources and the existing face/model licence texts without overwriting an existing output. It is deliberately scoped to icons, models and inference runtime, **not** a complete dependency notice roll-up.

Verification: actionlint passed for both changed workflows. PowerShell 7 on Linux with local archive fixtures and Linux 7-Zip rejected each corrupt input before unpacking and accepted both authentic inputs. The package helper accepted legacy and current test layouts and rejected a missing incoming notice or mixed folder. Running the Linux and Windows release packaging steps on Linux with synthetic executable, library and model payloads produced all four archives with identical MIT and notice texts. Core archives omitted the large tag models. The PowerShell helper performed real directory moves with process creation stubbed; both old and current layouts passed success and simulated launch-failure restoration on Linux. Native Windows CI and PowerShell 5.1 remain separate tests.

An isolated Apple Silicon release bundle passed plist and strict deep ad-hoc signature checks. An archived core copy passed the same signature check after unpacking and restoring the two original tag models. The notice file matched the Linux and Windows fixtures byte-for-byte. No real installation was changed. This does not exercise a signed network upgrade or notarisation.

Before the release job signs the update manifest, `python3 scripts/package-notices.py dist --verify-release <version>` checks the project licence and generated notices inside all six archives against the checkout, allowing CRLF differences. A synthetic six-archive check rejected missing and altered notices. Passing this check does not establish licence compliance beyond those files.

## Embedded resources and packaging

- `src/main.rs` registers `AllAssets`. `gpui-kit-assets` 1.0.0 declares Apache-2.0 for code but includes `LICENSE-LUCIDE` with separate Lucide ISC and Feather MIT notices. Both icon notices are now included in the generated file.
- YuNet and SFace have shipped MIT and Apache-2.0 files. The generated file associates the Apache-2.0 text with both tagging models. `assets/tags/README.md` identifies the SigLIP 2 ONNX conversion, WD model and vocabulary provenance. `danbooru_tags.csv` matched the upstream `selected_tags.csv` byte-for-byte. Publisher metadata matched the pinned model file hashes for [WD ViT](https://huggingface.co/SmilingWolf/wd-vit-tagger-v3/tree/7f6b584d0bd3f55c4531f14ba3d4761b2bccdc0f) and the [ONNX conversion](https://huggingface.co/onnx-community/siglip2-base-patch16-256-ONNX/tree/d1114256522a37ffa257a0a58017348ab0058db2). WD and the [Google base model](https://huggingface.co/google/siglip2-base-patch16-256/tree/3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab) declare Apache-2.0. The conversion references the Google base but has no separate licence field. Confirm conversion and vocabulary rights before publication. A model licence does not automatically document the origin of every associated dataset.
- Preserve Natural Earth attribution for `src/media/land.txt`. Confirm publication rights and privacy for the embedded guide images, including creator previews and People examples; no personal material should enter release evidence.
- All three full and core packaging paths now carry the project MIT text and `THIRD_PARTY_NOTICES.txt`. The portable updater accepts older installations without the new file, but requires it for candidates. Keep `src/update/portable.rs` and `src/update/portable.ps1` in sync with future layout changes.

## Recheck each build

```sh
app=target/AssetVault.app/Contents
otool -L "$app/MacOS/assetvault" "$app"/Frameworks/*.dylib
strings "$app"/Frameworks/libavcodec.*.dylib | grep -E 'license:|--enable-gpl'
find "$app" \( -iname '*license*' -o -iname '*notice*' -o -iname '*copying*' \)
readelf -d target/release/assetvault | grep NEEDED  # Linux
```

Record checksums, runtime versions, licence evidence and source locations for the actual distributed files. Check native dependency advisories against those versions; RustSec does not cover that work. Inspect Windows DLL imports with platform tools and verify all notices after extracting each archive. No release signing, model transfers or installation changes are required for this review.
