#!/usr/bin/env bash
# Build a Debian/Ubuntu .deb from the Linux full release tarball.
# Usage: scripts/package-deb.sh <AssetVault-<ver>-linux-x86_64.tar.gz> [outdir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARBALL="${1:?usage: $0 <linux-release.tar.gz> [outdir]}"
OUTDIR="${2:-$ROOT/dist}"
VERSION="${ASSETVAULT_VERSION:-$(sed -n '/^\[package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
TARBALL="$(cd "$(dirname "$TARBALL")" && pwd)/$(basename "$TARBALL")"
[ -f "$TARBALL" ] || { echo "Missing release tarball: $TARBALL" >&2; exit 1; }
mkdir -p "$OUTDIR"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
tar -xzf "$TARBALL" -C "$WORK"
SRC="$WORK/AssetVault-linux-x86_64"
[ -x "$SRC/assetvault" ] || { echo "Missing assetvault binary in tarball" >&2; exit 1; }

PKG="$WORK/pkg"
install -d "$PKG/DEBIAN" \
  "$PKG/usr/lib/assetvault" \
  "$PKG/usr/bin" \
  "$PKG/usr/share/applications" \
  "$PKG/usr/share/icons/hicolor/256x256/apps" \
  "$PKG/usr/share/metainfo" \
  "$PKG/usr/share/doc/assetvault"
cp -a "$SRC/." "$PKG/usr/lib/assetvault/"
rm -f "$PKG/usr/lib/assetvault/AssetVault.desktop" "$PKG/usr/lib/assetvault/assetvault.png"

cat > "$PKG/usr/bin/assetvault" <<'LAUNCHER'
#!/bin/sh
export ASSETVAULT_FACE_MODELS="${ASSETVAULT_FACE_MODELS:-/usr/lib/assetvault/faces}"
export ASSETVAULT_TAG_MODELS="${ASSETVAULT_TAG_MODELS:-/usr/lib/assetvault/tags}"
export ORT_DYLIB_PATH="${ORT_DYLIB_PATH:-/usr/lib/assetvault/libonnxruntime.so}"
exec /usr/lib/assetvault/assetvault "$@"
LAUNCHER
chmod 755 "$PKG/usr/bin/assetvault" "$PKG/usr/lib/assetvault/assetvault"

install -m644 "$ROOT/packaging/assetvault.desktop" "$PKG/usr/share/applications/assetvault.desktop"
install -m644 "$ROOT/packaging/assetvault.metainfo.xml" "$PKG/usr/share/metainfo/assetvault.metainfo.xml"
install -m644 "$ROOT/assets/icon-256.png" "$PKG/usr/share/icons/hicolor/256x256/apps/assetvault.png"
install -m644 "$SRC/README.md" "$PKG/usr/share/doc/assetvault/README.md"
install -m644 "$SRC/THIRD_PARTY_NOTICES.txt" "$PKG/usr/share/doc/assetvault/THIRD_PARTY_NOTICES.txt"
install -m644 "$SRC/SOURCE-OFFER.md" "$PKG/usr/share/doc/assetvault/SOURCE-OFFER.md"
{
  printf 'Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n'
  printf 'Upstream-Name: AssetVault\nSource: https://github.com/rowlandwatkins/assetvault\n\n'
  printf 'Files: usr/bin/assetvault usr/lib/assetvault/assetvault usr/share/applications/assetvault.desktop usr/share/metainfo/assetvault.metainfo.xml usr/share/doc/assetvault/README.md usr/share/doc/assetvault/SOURCE-OFFER.md usr/share/doc/assetvault/changelog.gz usr/share/icons/hicolor/256x256/apps/assetvault.png\n'
  printf 'Copyright: Rowland Watkins\nLicense: GPL-3.0-or-later\n'
  sed 's/^/ /; s/^ $/ ./' "$SRC/LICENSE"
  printf '\n# Bundled third-party components retain their own licences.\n'
  printf '# See THIRD_PARTY_NOTICES.txt in this directory and /usr/lib/assetvault/.\n'
} > "$PKG/usr/share/doc/assetvault/copyright"
gzip -9n -c "$ROOT/docs/update-release-note.md" > "$PKG/usr/share/doc/assetvault/changelog.gz"
find "$PKG/usr/share/doc/assetvault" -type f -exec chmod 644 {} +

# Resolve shared-library dependencies when running on Debian/Ubuntu with
# dpkg-dev and package metadata available; otherwise keep a conservative list.
DEPS=""
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
  mkdir -p "$WORK/shlibs/debian"
  printf 'Source: assetvault\n\nPackage: assetvault\nArchitecture: amd64\n' > "$WORK/shlibs/debian/control"
  if OUT="$(cd "$WORK/shlibs" && dpkg-shlibdeps -O "$PKG/usr/lib/assetvault/assetvault" 2>/dev/null)"; then
    DEPS="$(printf '%s\n' "$OUT" | sed -n 's/^shlibs:Depends=//p' | head -1)"
  fi
fi
if [ -z "$DEPS" ]; then
  DEPS="libc6, libgcc-s1, libstdc++6, libfontconfig1, libwayland-client0, libwayland-cursor0, libwayland-egl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libvulkan1, libmpv2, libasound2t64 | libasound2"
fi
# The runtime must be able to load libmpv's dependencies on the target.
for pkg in libmpv2 libvulkan1; do
  case "$DEPS" in *"$pkg"*) ;; *) DEPS="$DEPS, $pkg" ;; esac
done

INSTALLED_SIZE="$(du -sk "$PKG/usr" | awk '{print $1}')"
cat > "$PKG/DEBIAN/control" <<CONTROL
Package: assetvault
Version: ${VERSION}-1
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: Rowland Watkins
Installed-Size: ${INSTALLED_SIZE}
Depends: ${DEPS}
Homepage: https://github.com/rowlandwatkins/assetvault
Description: Local-first desktop asset manager for image folders, 3D models and encrypted vaults
 AssetVault browses image folders, 3D models and encrypted .pvlib vaults with
 metadata, local face recognition, semantic tags, GPS maps, an AI Browser for
 Civitai, and native video playback. This package includes the bundled models
 and ONNX Runtime; libmpv and the system graphics stack are separate packages.
CONTROL
find "$PKG" -type d -exec chmod 755 {} +
chmod 755 "$PKG/DEBIAN"
chmod 644 "$PKG/DEBIAN/control"

OUT="$OUTDIR/AssetVault-${VERSION}-linux-amd64.deb"
dpkg-deb --root-owner-group --build "$PKG" "$OUT" >/dev/null
sha256sum "$OUT" > "${OUT}.sha256"
echo "Built $OUT"
