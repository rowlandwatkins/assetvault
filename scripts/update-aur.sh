#!/usr/bin/env bash
# Render packaging/aur/PKGBUILD and .SRCINFO for a released version.
# Usage: scripts/update-aur.sh <version> <sha256-of-linux-full-tarball>
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${1:?usage: $0 <version> <sha256>}"
SHA="${2:?usage: $0 <version> <sha256>}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected numeric version" >&2; exit 1; }
[[ "$SHA" =~ ^[0-9a-f]{64}$ ]] || { echo "Expected hex sha256" >&2; exit 1; }
mkdir -p "$ROOT/packaging/aur"
sed -e "s/@PKGVER@/${VERSION}/g" -e "s/@SHA256@/${SHA}/g" \
  "$ROOT/packaging/PKGBUILD.in" > "$ROOT/packaging/aur/PKGBUILD"
command -v makepkg >/dev/null || { echo "makepkg not found; PKGBUILD generated but .SRCINFO not refreshed" >&2; exit 1; }
[ "$(id -u)" -ne 0 ] || { echo "makepkg must run as a normal user" >&2; exit 1; }
(
  cd "$ROOT/packaging/aur"
  makepkg --printsrcinfo > .SRCINFO.new
  mv .SRCINFO.new .SRCINFO
)
echo "Updated packaging/aur/PKGBUILD and .SRCINFO for v${VERSION}"
