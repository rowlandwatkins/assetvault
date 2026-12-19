#!/usr/bin/env bash
# Fetch the pinned SigLIP 2 vision model and WD ViT Tagger v3 (Danbooru)
# model used by semantic image tagging.
# With --with-builder also fetch the text tower + tokenizer needed to rebuild
# labels.bin with scripts/make-tag-labels.py.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="${ASSETVAULT_TAG_MODELS:-$ROOT/assets/tags}"
WITH_BUILDER=0
for arg in "$@"; do
    case "$arg" in
        --with-builder) WITH_BUILDER=1 ;;
        *) DEST="$arg" ;;
    esac
done
mkdir -p "$DEST"

BASE="https://huggingface.co/onnx-community/siglip2-base-patch16-256-ONNX/resolve/main"

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

fetch() {
    local name="$1" remote="$2" sha="$3"
    local out="$DEST/$name"
    if [ -f "$out" ] && [ "$(hash_file "$out")" = "$sha" ]; then
        echo "ok $name"
        return 0
    fi
    echo "fetching $name"
    curl -fL --retry 3 "$BASE/$remote" -o "$out.tmp"
    local have
    have="$(hash_file "$out.tmp")"
    if [ "$have" != "$sha" ]; then
        rm -f "$out.tmp"
        echo "checksum mismatch for $name: got $have, expected $sha" >&2
        return 1
    fi
    mv "$out.tmp" "$out"
}

fetch vision_model_fp16.onnx onnx/vision_model_fp16.onnx \
  "fe9ad8020a6d3d98d394c9be8f07064066135fc2f87ec11692de0b677c0ac4db"

# WD ViT Tagger v3 (Danbooru, Apache-2.0), 378 MB. The matching
# danbooru_tags.csv is committed under assets/tags/.
WD14_BASE="https://huggingface.co/SmilingWolf/wd-vit-tagger-v3/resolve/main"
if [ -f "$DEST/wd-vit-tagger-v3.onnx" ] && [ "$(hash_file "$DEST/wd-vit-tagger-v3.onnx")" = "35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6" ]; then
    echo "ok wd-vit-tagger-v3.onnx"
else
    echo "fetching wd-vit-tagger-v3.onnx"
    curl -fL --retry 3 "$WD14_BASE/model.onnx" -o "$DEST/wd-vit-tagger-v3.onnx.tmp"
    have="$(hash_file "$DEST/wd-vit-tagger-v3.onnx.tmp")"
    if [ "$have" != "35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6" ]; then
        rm -f "$DEST/wd-vit-tagger-v3.onnx.tmp"
        echo "checksum mismatch for wd-vit-tagger-v3.onnx: got $have" >&2
        exit 1
    fi
    mv "$DEST/wd-vit-tagger-v3.onnx.tmp" "$DEST/wd-vit-tagger-v3.onnx"
fi

if [ "$WITH_BUILDER" -eq 1 ]; then
    fetch text_model_int8.onnx onnx/text_model_int8.onnx \
      "6f59b39d880c413042314b79302b74d0dd93b273caf8fbfdb1eb2df61a7fefd4"
    fetch tokenizer.json tokenizer.json \
      "cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322"
fi

if [ ! -f "$DEST/labels.bin" ] || [ ! -f "$DEST/danbooru_tags.csv" ]; then
    echo "warning: $DEST/labels.bin or danbooru_tags.csv is missing" >&2
fi
