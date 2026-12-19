#!/usr/bin/env bash
# Fetch the pinned OpenCV Zoo models used by AssetVault's face engine.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="${1:-$ROOT/assets/faces}"
mkdir -p "$DEST"

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

fetch() {
    local name="$1" url="$2" sha="$3"
    local out="$DEST/$name"
    if [ -f "$out" ]; then
        local have
        have="$(hash_file "$out")"
        if [ "$have" = "$sha" ]; then
            echo "ok $name"
            return
        fi
    fi
    echo "fetching $name"
    curl -fL --retry 3 "$url" -o "$out.tmp"
    local have
    have="$(hash_file "$out.tmp")"
    if [ "$have" != "$sha" ]; then
        rm -f "$out.tmp"
        echo "checksum mismatch for $name: got $have, expected $sha" >&2
        exit 1
    fi
    mv "$out.tmp" "$out"
}

fetch face_detection_yunet_2026may.onnx \
  "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/face_detection_yunet/face_detection_yunet_2026may.onnx" \
  "ebafce4e3c118d6554634be5c27ab333b4c047a9a8c3faf1d7cf93101c22f0f0"

fetch face_recognition_sface_2021dec_int8.onnx \
  "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/face_recognition_sface/face_recognition_sface_2021dec_int8.onnx" \
  "2b0e941e6f16cc048c20aee0c8e31f569118f65d702914540f7bfdc14048d78a"
