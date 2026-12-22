# Linux packaging: .deb, pacman and AppImage

Linux release packaging is built from the same full Linux release tarball as
the existing `AssetVault-<version>-linux-x86_64.tar.gz`. The core/full v2
in-app updater remains authoritative for the portable tarball installation.

## Formats

| Format | Output | Runtime/update notes |
| --- | --- | --- |
| Debian/Ubuntu | `AssetVault-<version>-linux-amd64.deb` | Installs `/usr/lib/assetvault/`, a `/usr/bin/assetvault` launcher, desktop/icon/metainfo and docs. Depends on system `libmpv2`, `libvulkan1` and graphics stack; models and ONNX Runtime are bundled. |
| Arch/pacman | `AssetVault-<version>-1-x86_64.pkg.tar.zst` | Same installed layout; built with `makepkg` in an `archlinux:base-devel` container in release CI. |
| AppImage | `AssetVault-<version>-x86_64.AppImage` | Full-only, single-file image with `libmpv`/FFmpeg dependencies, ONNX Runtime, models and resources bundled. **Manual updates only**; the in-app updater detects `$APPIMAGE` and offers a release-page link instead of self-install. |

The `.deb` and pacman packages depend on the distribution’s `libmpv` and
Vulkan graphics stack. The AppImage bundles `libmpv` and its linked codec
libraries, but never glibc or the host Vulkan driver; users still need a
Vulkan-capable driver and an X11/XWayland session. AppImages need FUSE2 on
many distributions; `--appimage-extract-and-run` works without FUSE. AppImage
builds are **manual-update** because their read-only squashfs cannot preserve
the tag models the way the core/full tarball updater does.

## Building locally

Start from a full Linux release tarball, or create one with the release job
layout (`AssetVault-linux-x86_64/` containing the binary, ONNX Runtime,
`faces/`, `tags/`, README, LICENSE, notices, desktop file and icon):

```sh
bash scripts/package-deb.sh AssetVault-0.5.3-linux-x86_64.tar.gz dist
bash scripts/package-pacman.sh AssetVault-0.5.3-linux-x86_64.tar.gz dist
bash scripts/package-appimage.sh AssetVault-0.5.3-linux-x86_64.tar.gz dist
```

`package-pacman.sh` runs `makepkg` as a non-root user and therefore works on
Arch/Manjaro or inside an `archlinux:base-devel` container. `package-appimage.sh`
downloads pinned SHA-256 `linuxdeploy`/`appimagetool` tools into
`target/packaging-tools` (override with `LINUXDEPLOY`, `APPIMAGETOOL` or
`ASSETVAULT_PACKAGE_TOOLS`); it verifies that the image extracts without FUSE
and contains `libmpv`, then writes a SHA-256 checksum.

## AUR status

AUR is intentionally skipped and is not a supported release format. The
historical files under `packaging/aur/` and `scripts/update-aur.sh` are kept
for reference only; they are not maintained or checked by release CI. Use the
pacman package, portable tarball, `.deb`, or AppImage instead.

The release workflow builds and uploads `.deb`, AppImage and pacman packages
alongside the existing tarballs/zip files. They are **not** added to the v2
updater manifest routes; Linux in-app updates continue to apply to the
portable tarball installation only.
