#!/usr/bin/env bash
#
# Build PrismVault as a macOS .app bundle.
#
# Usage:
#   ./build-app.sh              # debug build
#   ./build-app.sh release      # release build
#
# scripts/build-app-store.sh sets ASSETVAULT_APP_STORE=1 for the Mac App Store.
#
# Output: target/AssetVault.app. With ASSETVAULT_PLAYBACK_PREFIX set, use
# a fresh target/playback.XXXXXXXX directory, never the normal app bundle.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# The bundle file name stays AssetVault.app: installed updaters look for it.
APP_NAME="AssetVault"
BUNDLE_ID="me.rowlandwatkins.prismvault.direct"
# The App Store edition is a separate app, so both can be installed. src/edition.rs
# holds the same two IDs.
[[ -z "${ASSETVAULT_APP_STORE:-}" ]] || BUNDLE_ID="me.rowlandwatkins.prismvault"
VERSION="${ASSETVAULT_VERSION:-$(sed -n '/^\[package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
if [[ -z "$VERSION" ]]; then
    echo "✗ Could not determine version from Cargo.toml" >&2
    exit 1
fi

# Releases up to 0.7.0 all said 1. 0.8.0 becomes 8000, and it only ever grows.
BUILD_NUMBER=$(awk -F'[.-]' '{print $1 * 1000000 + $2 * 1000 + $3}' <<<"$VERSION")
# Apple never accepts a build number twice. For another App Store upload of the
# same version, ASSETVAULT_BUILD_REVISION=1 makes 8000 into 8000.1.
if [[ -n "${ASSETVAULT_BUILD_REVISION:-}" ]]; then
    [[ "$ASSETVAULT_BUILD_REVISION" =~ ^[1-9][0-9]?$ ]] || { echo '✗ ASSETVAULT_BUILD_REVISION must be 1 to 99' >&2; exit 1; }
    BUILD_NUMBER="$BUILD_NUMBER.$ASSETVAULT_BUILD_REVISION"
fi

# Parse flags
PROFILE="debug"
if [[ "${1:-}" == "release" ]]; then
    PROFILE="release"
fi

CARGO_PROFILE_FLAG=""
if [[ "$PROFILE" == "release" ]]; then
    CARGO_PROFILE_FLAG="--release"
fi

APP_STORE="${ASSETVAULT_APP_STORE:-}"
BIN_NAME="assetvault"
BIN_PATH="target/${PROFILE}/${BIN_NAME}"
DIST_DIR="$SCRIPT_DIR/target"
PLAYBACK="${ASSETVAULT_PLAYBACK_PREFIX:-}"
if [[ -n "$PLAYBACK" ]]; then
    PLAYBACK="$(cd "$PLAYBACK" && pwd -P)"
    test -f "$PLAYBACK/lib/libmpv.2.dylib" || { echo 'Missing experimental libmpv' >&2; exit 1; }
    mkdir -p "$DIST_DIR"
    DIST_DIR="$(mktemp -d "$DIST_DIR/playback.XXXXXXXX")"
fi
APP_DIR="${DIST_DIR}/${APP_NAME}.app"
MACOS_DIR="${APP_DIR}/Contents/MacOS"
RESOURCES_DIR="${APP_DIR}/Contents/Resources"

echo "▸ Building ${APP_NAME} (${PROFILE})…"
if [[ -n "$APP_STORE" ]]; then
    # The staged copy replaces one toolkit crate, so its lock file must change;
    # build-app-store.sh checks that nothing else did.
    cargo build $CARGO_PROFILE_FLAG --no-default-features --features app-store
else
    cargo build --locked $CARGO_PROFILE_FLAG
fi

if [[ ! -x "$BIN_PATH" ]]; then
    echo "✗ Binary not found at $BIN_PATH"
    exit 1
fi

echo "▸ Creating ${APP_NAME}.app bundle…"
rm -rf "$APP_DIR"
# Clean up the legacy bundle from before the rename.
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"
cp "$SCRIPT_DIR/LICENSE" "$SCRIPT_DIR/SOURCE-OFFER.md" "$RESOURCES_DIR/"
python3 "$SCRIPT_DIR/scripts/package-notices.py" ${APP_STORE:+--app-store} "$RESOURCES_DIR"

# Info.plist
cat > "${APP_DIR}/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>PrismVault</string>
    <key>CFBundleDisplayName</key>
    <string>PrismVault</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleVersion</key>
    <string>${BUILD_NUMBER}</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleExecutable</key>
    <string>${BIN_NAME}</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.photography</string>
    <key>NSPhotoLibraryUsageDescription</key>
    <string>PrismVault reads images from folders you select.</string>
    <key>LSSupportsOpeningDocumentsInPlace</key>
    <true/>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Image</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>png</string>
                <string>jpg</string>
                <string>jpeg</string>
                <string>gif</string>
                <string>bmp</string>
                <string>webp</string>
                <string>tiff</string>
                <string>tif</string>
                <string>heic</string>
                <string>heif</string>
                <string>avif</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Folder</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>None</string>
            <key>CFBundleTypeOSTypes</key>
            <array>
                <string>fldr</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
PLIST

# Copy binary
cp "$BIN_PATH" "${MACOS_DIR}/${BIN_NAME}"
chmod +x "${MACOS_DIR}/${BIN_NAME}"

# PkgInfo
echo -n "APPL????" > "${APP_DIR}/Contents/PkgInfo"

# Copy app icon
ICON_SRC="${ICON_SRC:-$SCRIPT_DIR/resources/AppIcon.icns}"
if [[ -f "$ICON_SRC" ]]; then
    cp "$ICON_SRC" "${RESOURCES_DIR}/AppIcon.icns"
    echo "  Icon: $ICON_SRC"
else
    echo "  (no AppIcon.icns found, skipping icon)"
fi

# Bundle dynamic libraries (libmpv and its Homebrew dependencies) into the
# app bundle so the release .app does not require Homebrew on the user's Mac.
FRAMEWORKS_DIR="${APP_DIR}/Contents/Frameworks"
DYLIBS_BUNDLER="${DYLIBS_BUNDLER:-}"
if [[ -z "$DYLIBS_BUNDLER" ]]; then
    for candidate in /opt/homebrew/bin/dylibbundler /usr/local/bin/dylibbundler "$(command -v dylibbundler 2>/dev/null || true)"; do
        if [[ -n "$candidate" && -x "$candidate" ]]; then
            DYLIBS_BUNDLER="$candidate"
            break
        fi
    done
fi

if [[ -n "$APP_STORE" ]]; then
    if otool -L "${MACOS_DIR}/${BIN_NAME}" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/Library/)'; then
        echo "✗ The App Store build must use only Apple's own libraries" >&2
        exit 1
    fi
elif [[ -n "$DYLIBS_BUNDLER" ]]; then
    echo "▸ Bundling dynamic libraries (libmpv and dependencies)…"
    search=/opt/homebrew/lib
    if [[ -n "$PLAYBACK" ]]; then
        search="$PLAYBACK/lib"
        python3 scripts/playback-bundle.py select "$APP_DIR" "$PLAYBACK"
    fi
    "$DYLIBS_BUNDLER" -od -b -ns \
        -x "${MACOS_DIR}/${BIN_NAME}" \
        -d "$FRAMEWORKS_DIR" \
        -p "@executable_path/../Frameworks" \
        -s "$search" \
        -s /usr/local/lib
    if ! find "$FRAMEWORKS_DIR" -type f -name '*.dylib' | grep -q .; then
        echo "✗ No dynamic libraries were bundled into ${FRAMEWORKS_DIR}" >&2
        exit 1
    fi
    EXTERNAL_REFS=$(
        {
            otool -L "${MACOS_DIR}/${BIN_NAME}"
            find "$FRAMEWORKS_DIR" -type f -name '*.dylib' -exec otool -L {} +
        } 2>/dev/null | grep -E '/opt/homebrew/|/usr/local/' || true
    )
    if [[ -n "$EXTERNAL_REFS" ]]; then
        echo "✗ Bundle still references external Homebrew libraries:" >&2
        echo "$EXTERNAL_REFS" >&2
        exit 1
    fi
    # dylibbundler can add an LC_RPATH that Rust/ld already embedded (notably
    # @executable_path/../Frameworks/), and dyld aborts on duplicate LC_RPATH
    # entries. Remove any duplicate rpaths from the executable and dylibs.
    dedupe_rpaths() {
        local file="$1" dup
        while :; do
            dup="$(otool -l "$file" 2>/dev/null | awk '/cmd LC_RPATH/{getline; getline; sub(/^[ \t]*path /,""); sub(/ \(offset.*$/,""); print}' | sort | uniq -d | head -1)"
            [[ -z "$dup" ]] && break
            install_name_tool -delete_rpath "$dup" "$file"
        done
    }
    echo "▸ Deduplicating library search paths…"
    dedupe_rpaths "${MACOS_DIR}/${BIN_NAME}"
    while IFS= read -r -d '' lib; do
        dedupe_rpaths "$lib"
    done < <(find "$FRAMEWORKS_DIR" -type f -name '*.dylib' -print0)
elif [[ "$PROFILE" == "release" || -n "$PLAYBACK" ]]; then
    echo "✗ dylibbundler is required for release and experimental builds (brew install dylibbundler)" >&2
    exit 1
else
    echo "  (dylibbundler not found; skipping library bundling — brew install dylibbundler)"
fi

# Bundle face-recognition models and the ONNX Runtime dylib. Both are fetched
# from pinned upstream releases when missing from the working tree.
if [[ ! -f "$SCRIPT_DIR/assets/faces/face_detection_yunet_2026may.onnx" || ! -f "$SCRIPT_DIR/assets/faces/face_recognition_sface_2021dec_int8.onnx" ]]; then
    echo "▸ Fetching face models…"
    "$SCRIPT_DIR/scripts/fetch-face-models.sh"
fi
"$SCRIPT_DIR/scripts/fetch-ort.sh"
mkdir -p "${RESOURCES_DIR}/faces"
cp "$SCRIPT_DIR/assets/faces/"*.onnx "${RESOURCES_DIR}/faces/"
cp "$SCRIPT_DIR/assets/faces/README.md" "$SCRIPT_DIR/assets/faces/NOTICES.md" "${RESOURCES_DIR}/faces/"
mkdir -p "${RESOURCES_DIR}/faces/licenses"
cp "$SCRIPT_DIR/assets/faces/licenses/"* "${RESOURCES_DIR}/faces/licenses/"
if [[ ! -f "$SCRIPT_DIR/assets/tags/vision_model_fp16.onnx" || ! -f "$SCRIPT_DIR/assets/tags/wd-vit-tagger-v3.onnx" ]]; then
    echo "▸ Fetching semantic / Danbooru tag models…"
    "$SCRIPT_DIR/scripts/fetch-tag-models.sh"
fi
mkdir -p "${RESOURCES_DIR}/tags"
cp "$SCRIPT_DIR/assets/tags/vision_model_fp16.onnx" "$SCRIPT_DIR/assets/tags/wd-vit-tagger-v3.onnx" "$SCRIPT_DIR/assets/tags/labels.bin" "$SCRIPT_DIR/assets/tags/labels.txt" "$SCRIPT_DIR/assets/tags/danbooru_tags.csv" "$SCRIPT_DIR/assets/tags/README.md" "${RESOURCES_DIR}/tags/"
mkdir -p "${RESOURCES_DIR}/tags/licenses"
cp "$SCRIPT_DIR/assets/tags/licenses/"* "${RESOURCES_DIR}/tags/licenses/"
mkdir -p "$FRAMEWORKS_DIR"
cp "$SCRIPT_DIR/assets/ort/macos-arm64/libonnxruntime.dylib" "${FRAMEWORKS_DIR}/libonnxruntime.dylib"

# The app needs the newest macOS that any bundled library was built for.
MIN_MACOS=$(
    { echo 13.0; find "$MACOS_DIR" "$FRAMEWORKS_DIR" -type f -exec vtool -show-build {} \; 2>/dev/null | awk '$1 == "minos" {print $2}'; } | sort -V | tail -1
)
/usr/libexec/PlistBuddy -c "Set :LSMinimumSystemVersion $MIN_MACOS" "$APP_DIR/Contents/Info.plist"
echo "  Requires macOS $MIN_MACOS or later"

if [[ -n "$PLAYBACK" ]]; then
    python3 scripts/playback-bundle.py check "$APP_DIR" "$PLAYBACK"
fi
if [[ -n "$APP_STORE" ]]; then
    # The Store edition does not offer Danbooru tags.
    rm -f "${RESOURCES_DIR}/tags/wd-vit-tagger-v3.onnx" "${RESOURCES_DIR}/tags/danbooru_tags.csv"
    # App Store Connect asked for no encryption documents, with France left out.
    # See docs/mac-app-store.md before changing the countries or the encryption.
    /usr/libexec/PlistBuddy -c 'Add :ITSAppUsesNonExemptEncryption bool false' "$APP_DIR/Contents/Info.plist"
else
    bash "$SCRIPT_DIR/scripts/sign-macos-app.sh" "$APP_DIR"
fi

echo ""
echo "✓ Built: ${APP_DIR}"
echo "  Run:   open ${APP_DIR}"
echo "  Size:  $(du -sh "$APP_DIR" | cut -f1)"
