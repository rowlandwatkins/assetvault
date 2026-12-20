#!/usr/bin/env bash
# Build an Arch Linux pacman package from the Linux full release tarball.
# Requires makepkg (Arch/Manjaro). Usage: scripts/package-pacman.sh <linux-release.tar.gz> [outdir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARBALL="${1:?usage: $0 <linux-release.tar.gz> [outdir]}"
OUTDIR="${2:-$ROOT/dist}"
VERSION="${ASSETVAULT_VERSION:-$(sed -n '/^\[package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
TARBALL="$(cd "$(dirname "$TARBALL")" && pwd)/$(basename "$TARBALL")"
[ -f "$TARBALL" ] || { echo "Missing release tarball: $TARBALL" >&2; exit 1; }
command -v makepkg >/dev/null || { echo "makepkg not found (run on Arch or Manjaro)" >&2; exit 1; }
[ "$(id -u)" -ne 0 ] || { echo "makepkg must run as a normal user, not root" >&2; exit 1; }
mkdir -p "$OUTDIR"
OUTDIR="$(cd "$OUTDIR" && pwd)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/src" "$WORK/pkgbuild"
cp "$TARBALL" "$WORK/src/AssetVault-${VERSION}-linux-x86_64.tar.gz"
SHA="$(sha256sum "$TARBALL" | awk '{print $1}')"
sed -e "s/@PKGVER@/${VERSION}/g" -e "s/@SHA256@/${SHA}/g" "$ROOT/packaging/PKGBUILD.in" > "$WORK/pkgbuild/PKGBUILD"
(
  cd "$WORK/pkgbuild"
  PKGDEST="$OUTDIR" SRCDEST="$WORK/src" makepkg --nodeps --noconfirm --cleanbuild --force --nocheck
)
PKG=$(ls -t "$OUTDIR"/assetvault-${VERSION}-1-x86_64.pkg.tar.zst 2>/dev/null | head -1)
[ -n "$PKG" ] || { echo "makepkg did not produce a package" >&2; exit 1; }
sha256sum "$PKG" > "${PKG}.sha256"
OUT="$OUTDIR/AssetVault-${VERSION}-1-x86_64.pkg.tar.zst"
[ "$PKG" = "$OUT" ] || cp "$PKG" "$OUT"
sha256sum "$OUT" > "${OUT}.sha256"
rm -f "$PKG.sha256" "$OUTDIR/assetvault-${VERSION}-1-x86_64.pkg.tar.zst"
echo "Built $OUT"
