# CI and releases

## Continuous integration — `.github/workflows/macos.yml`

Runs on GitHub Actions for `rowlandwatkins/assetvault` (branch `master`,
pull requests and `workflow_dispatch`) on the `macos-15` Apple silicon runner:

0. Fetch the exact Sequoia playback bottles with `scripts/fetch-macos-bottles.py` into the runner's disposable `/opt/homebrew`, relocate them and verify all locked UUIDs. Never pour with `--force` into a real workstation Homebrew.
1. `cargo test`
2. `bash build-app.sh release`
3. `ditto -c -k --keepParent target/AssetVault.app AssetVault-macos-15.app.zip`
4. upload the zip as a workflow artifact (14-day retention)

`actions/checkout@v7` is required: PrismVault uses **SHA-256 Git object format**,
which `actions/checkout@v4` cannot fetch (it initialises a SHA-1 repository and
fails seeing a 64-character commit id). `actions/upload-artifact@v7` is used for
the same Node runtime generation. `macos-14` is no longer available; use
`macos-15` (or newer).

## Windows CI — `.github/workflows/windows.yml`

Runs on `windows-latest` for pushes to `master` or the `ci/windows-installer`
rehearsal branch, pull requests, and manual dispatch:

1. install MinGW (`mingw-w64-x86_64-gcc`) from the runner's preinstalled MSYS2
2. install the Rust beta **GNU-host** toolchain
   (`beta-x86_64-pc-windows-gnu`) and set `RUSTUP_TOOLCHAIN` to it. A GNU host
   matters: with the default MSVC-host toolchain, build scripts (notably
   `embed-resource` in `gpui`) compile as MSVC and emit a resource `.lib`
   that MinGW's `ld` rejects with `file format not recognized`
3. build or download the pinned 16-DLL playback runtime through
   `.github/workflows/windows-playback.yml`, verify `evidence/report.json`
   against `docs/windows-playback-lock.json`, and expose the runtime as
   `LIBMPV_LIB_DIR` (link) and on `PATH` (runtime DLL). The opaque shinchiro
   DLL is no longer used.
4. `cargo test --locked --target x86_64-pc-windows-gnu`
5. `cargo build --release --locked --target x86_64-pc-windows-gnu`, then verify
   the executable's Windows GUI subsystem, headless MCP over redirected stdio,
   and native GUI launch
6. stage the full Windows payload (binary, runtime DLLs, models and notices) with
   `scripts/stage-windows-package.ps1`, the same staging script as tagged builds,
   and upload the portable ZIP and SHA-256
7. the separate installer job verifies and extracts that ZIP, builds an unsigned
   MSI with WiX 5.0.2, then checks install, file integrity, repair and uninstall on
   the disposable runner.
8. the same job builds `Setup.exe` from the MSI with pinned WiX Bal and Util
   extensions. Microsoft's x64 Visual C++ redistributable is verified by checksum
   and Authenticode to record its hash, but is not embedded. The rehearsal checks
   that Setup downloads that exact file from Microsoft, installs and uninstalls,
   and that the installed `onnxruntime.dll` loads.
9. a separate job packages the same ZIP as an MSIX, installs a copy signed with a
   throwaway certificate, and checks that it opens as the Store edition. It uploads
   the package only when the Partner Center identity variables are set. See
   [Microsoft Store package](microsoft-store.md).

Only private repositories upload `AssetVault-windows-x86_64-msi-unsigned` and
`AssetVault-windows-x86_64-setup-unsigned` with checksums (14 days). Public runs
validate the installers but keep both files off the artifact list. The portable
CI ZIP remains available. Tagged releases publish neither installer. See
[desktop installers](desktop-installers.md#windows-wix-msi).

The portable Windows filesystem helpers (`src/fsutil.rs`) use
`GetFileInformationByHandle`, `MoveFileExW` without replace, and no-follow
checks instead of the Unix `rustix` primitives.

## Face models and ONNX Runtime

Both macOS and Windows CI fetch the pinned OpenCV Zoo models and the official
ONNX Runtime 1.32.0 CPU runtime before testing and packaging
(`scripts/fetch-face-models.sh`, `scripts/fetch-ort.sh`, plus PowerShell steps
on Windows). The macOS `.app` bundle stores models in `Contents/Resources/faces`
and `libonnxruntime.dylib` in `Contents/Frameworks`; Linux archives carry
`faces/` and `libonnxruntime.so` beside `assetvault`; the Windows zip carries
`faces/` and `onnxruntime.dll` beside `assetvault.exe`. Windows also needs the
Microsoft Visual C++ x64 Redistributable for the official ONNX Runtime DLL.
The CI `Setup.exe` downloads and installs the required runtime when absent or
older than the pinned build. The portable ZIP and standalone MSI do not change system
runtimes; preinstall the redistributable separately for those packages.

## Semantic tag model

macOS/Linux CI and release jobs run `scripts/fetch-tag-models.sh --with-builder`
for WD ViT Tagger v3 and a reproducible SigLIP export from Google's canonical
checkpoint. Windows jobs use the same script through Bash. The hash-locked
Python 3.13 environment is created by `scripts/setup-siglip-exporter.sh`; CI
caches the environment, canonical checkpoint and exported models. No
onnx-community conversion is downloaded. Releases bundle both ONNX models,
`labels.bin`, `labels.txt`, `danbooru_tags.csv`, the licence notice and the
model README alongside `faces/`. `labels.bin` and `danbooru_tags.csv` are
committed under `assets/tags/`. Export evidence and dataset terms are in
`docs/siglip-onnx/`. The current vocabulary is an original
140-label PrismVault list; ONNX conversion/dataset rights remain explicit
distribution holds, not cleared by the model cards.

## Offline provenance and package checks

Run these from the project root (the first two need only the Python standard
library):

```shell
python3 scripts/test-guide-provenance.py   # 7 tests: guides, mock media, examples, vocabulary, SigLIP evidence
python3 scripts/test-build-land-data.py    # byte-identical Natural Earth regeneration
python3 scripts/test-update-manifest.py
python3 scripts/test-update-migration.py
python3 scripts/test-windows-toolchain.py
python3 scripts/test-package-windows-msi.py    # Python 3.12+; source-generation checks, not a native install
python3 scripts/test-package-windows-msix.py   # MSIX manifest and file mapping
python3 scripts/test-package-candidate.py
actionlint .github/workflows/*.yml
```

Both deterministic playback-source archives include the guide/map inputs and
these offline tests. Clean extraction must pass them before the archives are
treated as recipient evidence. This is provenance validation, not legal
clearance or a clean recipient application rebuild.

## Updates — core/full archives and signed manifest

Each platform release job also packages a `*-core-*` archive without the two
large tag ONNX models (`AssetVault-<version>-core-<platform>...`) alongside the
full offline archive. The `publish` job generates `latest.json` with archive
names, sizes, SHA-256 hashes and tag-model pins, signs it with OpenSSL Ed25519
using the repository secret `ASSETVAULT_UPDATE_SIGNING_KEY`, and uploads
`latest.json` + `latest.json.sig` to the GitHub Release. The public key is
embedded in `src/update.rs`. See [updates.md](updates.md).

## Release — `.github/workflows/release.yml`

Pushing a `v*` tag builds and publishes a GitHub Release with three platform jobs
plus a single publish job:

1. verify the tag (`vX.Y.Z`) matches `version` in `Cargo.toml`
2. **macOS arm64** (`macos-15`): fetch exact Sequoia bottles, `cargo test --locked`,
   `build-app.sh release` (version from `Cargo.toml`), verify every locked UUID,
   then `AssetVault-<version>-macOS-arm64.zip` + sha256
3. **Windows x86-64** (`windows-latest`): MinGW + `x86_64-pc-windows-gnu`,
   the pinned 16-DLL runtime from `windows-playback.yml`, test, build and package
   `assetvault.exe` + runtime DLLs as `AssetVault-<version>-windows-x86_64.zip`
   + sha256 and the deterministic Windows playback-source archive
4. **Linux x86-64** (`ubuntu-24.04`): install X11/Wayland/Vulkan dev packages
   and `libmpv-dev`, `cargo test --locked`, `cargo build --release --locked`, package
   `AssetVault-<version>-linux-x86_64.tar.gz` (binary, README, LICENSE,
   `AssetVault.desktop`, PNG icon) + sha256, then build
   `AssetVault-<version>-linux-amd64.deb`. AppImage is discontinued and CI
   rejects any AppImage artifact.
5. **Arch Linux** (`archlinux:base-devel` container, after Linux): run
   `scripts/package-pacman.sh` with `makepkg` to produce
   `AssetVault-<version>-1-x86_64.pkg.tar.zst` + sha256
6. **publish** (after all builds): download every artifact and create or
   update the GitHub Release with generated notes

### Cutting a release

```shell
# 1. Bump Cargo.toml/Cargo.lock and update release notes, migration/current-
#    version docs, task/progress ledgers and any candidate pins/tests.
#    build-app.sh reads the version from Cargo.toml automatically.
git add Cargo.toml Cargo.lock README.md TASKS.md docs scripts/test-webli-review.py
git commit -m "Release vX.Y.Z"
git push origin master

# 2. Tag and push — this triggers the release workflow.
git tag -a vX.Y.Z -m "PrismVault vX.Y.Z"
git push origin vX.Y.Z
```

The workflow publishes these assets on the GitHub Release:

- `AssetVault-<version>-macOS-arm64.zip` and `.sha256`
- `AssetVault-<version>-macos-playback-source.tar.gz` and `.sha256`
- `AssetVault-<version>-windows-x86_64.zip` and `.sha256` (contains
  `assetvault.exe` + the pinned runtime DLLs; unsigned, so SmartScreen may warn)
- `AssetVault-<version>-windows-playback-source.tar.gz` and `.sha256`
- `AssetVault-<version>-linux-x86_64.tar.gz` and `.sha256` (full + `-core-`)
- `AssetVault-<version>-linux-amd64.deb` and `.sha256`
- `AssetVault-<version>-1-x86_64.pkg.tar.zst` and `.sha256`
- signed v2 `latest.json` / `latest.json.sig` (tarball/zip routes only)

### Linux notes

The Linux archive is a portable folder containing the `assetvault` binary,
`AssetVault.desktop`, `assetvault.png`, README and LICENSE. The `.deb` and
pacman packages install the desktop metadata and resources and are updated by
reinstalling a newer package. **AppImage is discontinued**; new builds run with
`$APPIMAGE` set show a manual migration message and cannot self-update. Older
AppImage binaries are not changed retroactively and require manual migration.
See [packaging.md](packaging.md). Users need:

- an X11 or XWayland session with a Vulkan-capable GPU (or Mesa software
  Vulkan `llvmpipe`);
- runtime packages such as `libxcb`, `libxkbcommon-x11`, `libfontconfig`,
  `libvulkan1`, **`libmpv2`** (or `mpv`), and a file-picker backend
  (`xdg-desktop-portal` or `zenity`);
- a distribution with a glibc at least as new as Ubuntu 24.04 (or rebuild
  from source on an older distro).

HEIC/AVIF conversion uses macOS `sips` and is not available in the Linux
build; JPEG/PNG/WebP/TIFF viewing, vaults, AI browser (including native
libmpv video playback), model library and downloads are included.

On macOS, `build-app.sh` bundles libmpv and its Homebrew dependencies into
`AssetVault.app/Contents/Frameworks` with `dylibbundler`, rewrites references to
`@executable_path/../Frameworks`, and verifies no `/opt/homebrew` or
`/usr/local` paths remain before signing. Release builds require
`dylibbundler` (`brew install mpv dylibbundler`); the resulting app is
self-contained for playback (still ad-hoc signed unless a Developer ID /
notarization step is added).

### Signing and Gatekeeper

`build-app.sh` currently ad-hoc codesigns the app (`codesign --sign -`). It runs
on Apple silicon Macs, but other machines may show a Gatekeeper warning until
the user right-clicks → **Open** or clears the quarantine attribute:

```shell
xattr -dr com.apple.quarantine AssetVault.app
```

Proper distribution would need an Apple Developer ID Application certificate and
notarization (`xcrun notarytool`), stored as GitHub Actions secrets; the
release workflow can be extended for that later.
