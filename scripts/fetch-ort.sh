#!/usr/bin/env bash
# Fetch the pinned official ONNX Runtime CPU runtime into assets/ort/<platform>/.
# Supports Linux x86-64 and macOS arm64; Windows packaging uses PowerShell CI.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST_ROOT="${1:-$ROOT/assets/ort}"

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        platform="linux-x64"
        lib_sha="4213d6d8c42ac4754865849cb139d31fc39127db6a326babf90bbc81a6eb52fc"
        url="https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-linux-x64-1.32.0.tgz"
        sha="bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503"
        archive="onnxruntime-linux-x64-1.32.0.tgz"
        lib_member="onnxruntime-linux-x64-1.32.0/lib/libonnxruntime.so.1.32.0"
        lib_name="libonnxruntime.so"
        ;;
    Darwin-arm64)
        platform="macos-arm64"
        lib_sha="51c5a25a3dfafd74f62f403e6e0dc7881d97c0e627c703a4d9548c5677abc8fd"
        url="https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-osx-arm64-1.32.0.tgz"
        sha="8ddca23f532b9d4fbb279ba9b08dab6c0ac94fdc9aec2eb44a1db7049216c043"
        archive="onnxruntime-osx-arm64-1.32.0.tgz"
        lib_member="onnxruntime-osx-arm64-1.32.0/lib/libonnxruntime.1.32.0.dylib"
        lib_name="libonnxruntime.dylib"
        ;;
    *)
        echo "Unsupported platform for automatic ONNX Runtime fetch: $(uname -s)-$(uname -m)" >&2
        exit 1
        ;;
esac

DEST="$DEST_ROOT/$platform"
mkdir -p "$DEST"
OUT="$DEST/$lib_name"
if [ -e "$OUT" ] || [ -L "$OUT" ]; then
    if [ ! -f "$OUT" ] || [ -L "$OUT" ] || [ "$(hash_file "$OUT")" != "$lib_sha" ]; then
        echo "Unexpected cached runtime: $OUT. Move it aside before retrying." >&2
        exit 1
    fi
    echo "ok $platform/$lib_name"
    exit 0
fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
echo "fetching ONNX Runtime 1.32.0 ($platform)"
curl -fL --retry 3 "$url" -o "$TMP/$archive"
have="$(hash_file "$TMP/$archive")"
if [ "$have" != "$sha" ]; then
    echo "checksum mismatch for $archive: got $have, expected $sha" >&2
    exit 1
fi
tar -xzf "$TMP/$archive" -C "$TMP" "$lib_member"
if [ "$(hash_file "$TMP/$lib_member")" != "$lib_sha" ]; then
    echo "checksum mismatch for $lib_member" >&2
    exit 1
fi
cp "$TMP/$lib_member" "$OUT"
chmod +x "$OUT"
# Also expose it under the plain library name in models/ort lookups on dev.
echo "ok $platform/$lib_name"
