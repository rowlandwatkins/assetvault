#!/usr/bin/env bash
# Build a full x86-64 AppImage from the Linux full release tarball.
# Usage: scripts/package-appimage.sh <AssetVault-<ver>-linux-x86_64.tar.gz> [outdir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARBALL="${1:?usage: $0 <linux-release.tar.gz> [outdir]}"
OUTDIR="${2:-$ROOT/dist}"
VERSION="${ASSETVAULT_VERSION:-$(sed -n '/^\[package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
TARBALL="$(cd "$(dirname "$TARBALL")" && pwd)/$(basename "$TARBALL")"
[ -f "$TARBALL" ] || { echo "Missing release tarball: $TARBALL" >&2; exit 1; }
mkdir -p "$OUTDIR"
OUTDIR="$(cd "$OUTDIR" && pwd)"

TOOLS="${ASSETVAULT_PACKAGE_TOOLS:-$ROOT/target/packaging-tools}"
mkdir -p "$TOOLS"
LINUXDEPLOY_SHA="36afdc02a991409fc418c110ecc23b1d0e89b792b437551d64a165c585efb0a1"
APPIMAGETOOL_SHA="e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03"
fetch_tool() {
  local name="$1" url="$2" sha="$3"
  local dest="$TOOLS/$name"
  if [ ! -x "$dest" ]; then
    echo "Fetching $name…" >&2
    curl -fsSL --retry 3 --max-time 300 -o "$dest.part" "$url"
    printf '%s  %s\n' "$sha" "$dest.part" | sha256sum -c - >/dev/null
    mv "$dest.part" "$dest"
    chmod +x "$dest"
  else
    printf '%s  %s\n' "$sha" "$dest" | sha256sum -c - >/dev/null || {
      echo "Pinned checksum mismatch for $dest" >&2; exit 1;
    }
  fi
}
LINUXDEPLOY="${LINUXDEPLOY:-$TOOLS/linuxdeploy-x86_64.AppImage}"
APPIMAGETOOL="${APPIMAGETOOL:-$TOOLS/appimagetool-x86_64.AppImage}"
if [ ! -x "$LINUXDEPLOY" ]; then
  fetch_tool "linuxdeploy-x86_64.AppImage" \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage" \
    "$LINUXDEPLOY_SHA"
  LINUXDEPLOY="$TOOLS/linuxdeploy-x86_64.AppImage"
fi
if [ ! -x "$APPIMAGETOOL" ]; then
  fetch_tool "appimagetool-x86_64.AppImage" \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" \
    "$APPIMAGETOOL_SHA"
  APPIMAGETOOL="$TOOLS/appimagetool-x86_64.AppImage"
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
tar -xzf "$TARBALL" -C "$WORK"
SRC="$WORK/AssetVault-linux-x86_64"
[ -x "$SRC/assetvault" ] || { echo "Missing assetvault binary in tarball" >&2; exit 1; }

APPDIR="$WORK/AppDir"
install -d "$APPDIR/usr/bin" "$APPDIR/usr/lib/assetvault" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
  "$APPDIR/usr/share/metainfo" \
  "$APPDIR/usr/share/doc/assetvault"
cp -a "$SRC/assetvault" "$APPDIR/usr/bin/assetvault"
chmod 755 "$APPDIR/usr/bin/assetvault"
cp -a "$SRC/." "$APPDIR/usr/lib/assetvault/"
rm -f "$APPDIR/usr/lib/assetvault/assetvault" \
  "$APPDIR/usr/lib/assetvault/AssetVault.desktop" \
  "$APPDIR/usr/lib/assetvault/assetvault.png"
install -m644 "$ROOT/packaging/assetvault.desktop" "$APPDIR/usr/share/applications/assetvault.desktop"
cp "$APPDIR/usr/share/applications/assetvault.desktop" "$APPDIR/assetvault.desktop"
install -m644 "$ROOT/packaging/assetvault.metainfo.xml" "$APPDIR/usr/share/metainfo/assetvault.metainfo.xml"
install -m644 "$ROOT/assets/icon-256.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/assetvault.png"
cp "$APPDIR/usr/share/icons/hicolor/256x256/apps/assetvault.png" "$APPDIR/assetvault.png"
ln -sf assetvault.png "$APPDIR/.DirIcon"
install -m755 "$ROOT/packaging/AppRun" "$APPDIR/AppRun"
install -m644 "$SRC/README.md" "$APPDIR/usr/share/doc/assetvault/README.md"
install -m644 "$SRC/LICENSE" "$APPDIR/usr/share/doc/assetvault/LICENSE"
install -m644 "$SRC/THIRD_PARTY_NOTICES.txt" "$APPDIR/usr/share/doc/assetvault/THIRD_PARTY_NOTICES.txt"

# linuxdeploy collects the executable's shared libraries (including libmpv and
# its FFmpeg dependencies), patches rpaths and installs desktop/icon metadata.
APPIMAGE_EXTRACT_AND_RUN=1 "$LINUXDEPLOY" \
  --appdir "$APPDIR" \
  --executable "$APPDIR/usr/bin/assetvault" \
  --desktop-file "$ROOT/packaging/assetvault.desktop" \
  --icon-file "$ROOT/assets/icon-256.png" \
  --icon-filename assetvault \
  --custom-apprun "$ROOT/packaging/AppRun"
# Ensure the AppRun remains our env-setting launcher even if linuxdeploy copied
# an older one, and that the playback/runtime libraries were bundled.
install -m755 "$ROOT/packaging/AppRun" "$APPDIR/AppRun"
if ! find "$APPDIR/usr/lib" -maxdepth 1 -name 'libmpv.so*' | grep -q .; then
  echo "linuxdeploy did not bundle libmpv into AppDir/usr/lib" >&2
  exit 1
fi
if [ ! -f "$APPDIR/usr/lib/assetvault/libonnxruntime.so" ]; then
  echo "Missing bundled ONNX Runtime in AppDir" >&2
  exit 1
fi

OUT="$OUTDIR/AssetVault-${VERSION}-x86_64.AppImage"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" \
  --no-appstream --comp zstd "$APPDIR" "$OUT" >/dev/null
chmod 755 "$OUT"
# Verify the image can be extracted without FUSE and contains the bundled runtime.
VERIFY="$WORK/verify"
mkdir -p "$VERIFY"
(cd "$VERIFY" && "$OUT" --appimage-extract >/dev/null)
[ -x "$VERIFY/squashfs-root/AppRun" ] || { echo "AppImage AppRun missing" >&2; exit 1; }
[ -x "$VERIFY/squashfs-root/usr/bin/assetvault" ] || { echo "AppImage binary missing" >&2; exit 1; }
find "$VERIFY/squashfs-root/usr/lib" -maxdepth 1 -name 'libmpv.so*' | grep -q . || {
  echo "AppImage is missing bundled libmpv" >&2; exit 1;
}
sha256sum "$OUT" > "${OUT}.sha256"
echo "Built $OUT"
