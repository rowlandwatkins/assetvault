# Linux packaging: portable tarball, .deb and pacman

Linux release packaging is built from the same full Linux release tarball as
`AssetVault-<version>-linux-x86_64.tar.gz`. The core/full v2 in-app updater
remains authoritative for the portable tarball installation. For potential Windows
MSI and macOS DMG downloads, see the [desktop installer proposals](desktop-installers.md).

## Supported formats

| Format | Output | Runtime/update notes |
| --- | --- | --- |
| Portable tarball | `AssetVault-<version>-linux-x86_64.tar.gz` | Dedicated portable folder with signed core/full in-app updates. Uses the distribution's `libmpv` and Vulkan stack. |
| Debian/Ubuntu | `AssetVault-<version>-linux-amd64.deb` | Installs `/usr/lib/assetvault/`, a `/usr/bin/assetvault` launcher, desktop/icon/metainfo and docs. Depends on system `libmpv2`, `libvulkan1` and graphics stack; models and ONNX Runtime are bundled. Updates are managed by reinstalling a newer package. |
| Arch/pacman | `AssetVault-<version>-1-x86_64.pkg.tar.zst` | Same installed layout; built with `makepkg` in an `archlinux:base-devel` container in release CI. Updates are managed by reinstalling a newer package. |

All Linux packages need X11/XWayland, a Vulkan-capable driver and a glibc at
least as new as the build distribution. The `.deb` and pacman packages depend
on the distribution's `libmpv` rather than bundling a separate playback stack.

## Building locally

Start from a full Linux release tarball, or create one with the release job
layout (`AssetVault-linux-x86_64/` containing the binary, ONNX Runtime,
`faces/`, `tags/`, README, LICENSE, notices, desktop file and icon):

```sh
bash scripts/package-deb.sh AssetVault-0.6.0-linux-x86_64.tar.gz dist
bash scripts/package-pacman.sh AssetVault-0.6.0-linux-x86_64.tar.gz dist
```

`package-pacman.sh` runs `makepkg` as a non-root user and therefore works on
Arch/Manjaro or inside an `archlinux:base-devel` container.

## AppImage discontinued

AppImage is no longer a supported or published PrismVault format. The former
`scripts/package-appimage.sh` and AppImage-only `packaging/AppRun` have been
removed, and release CI rejects AppImage artifacts. New builds run with
`$APPIMAGE` set show a migration message in Settings and disable update checks
and downloads so the portable updater cannot try to replace a read-only
squashfs installation. This does **not** retroactively change v0.5.3 binaries:
existing AppImage users should stop using their built-in updater and manually
migrate to the portable tarball, `.deb`, or pacman package.

The dated AppImage inventories in
[the 2026-12-22 distribution review](distribution-review-2026-12-22.md) are
retained as historical evidence for the old v0.5.3 artifact, not as instructions
for building a replacement.

## AUR status

AUR is intentionally skipped and is not a supported release format. The
historical files under `packaging/aur/` and `scripts/update-aur.sh` are kept
for reference only; they are not maintained or checked by release CI. Use the
pacman package, portable tarball, or `.deb` instead.

The release workflow builds and uploads `.deb` and pacman packages alongside
the existing tarballs/zip files. They are **not** added to the v2 updater
manifest routes; Linux in-app updates continue to apply to the portable tarball
installation only.
