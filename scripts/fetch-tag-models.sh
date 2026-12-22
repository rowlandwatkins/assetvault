#!/usr/bin/env bash
# Fetch WD ViT Tagger v3 and reproducibly export Google's canonical SigLIP 2.
# No third-party ONNX conversion is downloaded. --with-builder also exports
# the text tower and tokenizer needed to rebuild labels.bin. --wd-only fetches
# only WD when the SigLIP files are supplied by another verified step.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="${ASSETVAULT_TAG_MODELS:-$ROOT/assets/tags}"
VENV="${ASSETVAULT_SIGLIP_VENV:-$ROOT/target/siglip-venv}"
CANONICAL="${ASSETVAULT_SIGLIP_CANONICAL:-$ROOT/target/siglip-canonical}"
WITH_BUILDER=0
WD_ONLY=0
for arg in "$@"; do
    case "$arg" in
        --with-builder) WITH_BUILDER=1 ;;
        --wd-only) WD_ONLY=1 ;;
        *) DEST="$arg" ;;
    esac
done
mkdir -p "$DEST"

VISION_SHA="bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3"
TEXT_SHA="5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d"
TOKENIZER_SHA="cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322"
WD_SHA="35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6"

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

matches() {
    local file="$1" expected="$2"
    [[ -f "$file" && "$(hash_file "$file")" == "$expected" ]]
}

if [[ "$WD_ONLY" -eq 0 ]]; then
    needs_export=0
    matches "$DEST/vision_model_fp16.onnx" "$VISION_SHA" || needs_export=1
    matches "$DEST/tokenizer.json" "$TOKENIZER_SHA" || needs_export=1
    if [[ "$WITH_BUILDER" -eq 1 ]] && ! matches "$DEST/text_model_int8.onnx" "$TEXT_SHA"; then
        needs_export=1
    fi
    if [[ "$needs_export" -eq 1 ]]; then
        "$ROOT/scripts/setup-siglip-exporter.sh"
        args=(
            --canonical-dir "$CANONICAL"
            --output-dir "$DEST"
        )
        if [[ "$WITH_BUILDER" -eq 1 ]]; then
            args+=(--with-text)
        fi
        if [[ -x "$VENV/bin/python" ]]; then
            EXPORTER_PYTHON="$VENV/bin/python"
        elif [[ -x "$VENV/Scripts/python.exe" ]]; then
            EXPORTER_PYTHON="$VENV/Scripts/python.exe"
        else
            echo "No Python executable found in $VENV" >&2
            exit 1
        fi
        "$EXPORTER_PYTHON" "$ROOT/scripts/export-siglip-onnx.py" "${args[@]}"
    fi
fi

# WD ViT Tagger v3 (Danbooru, Apache-2.0). The matching danbooru_tags.csv is
# committed under assets/tags/.
if ! matches "$DEST/wd-vit-tagger-v3.onnx" "$WD_SHA"; then
    echo "fetching wd-vit-tagger-v3.onnx"
    curl -fL --retry 3 "https://huggingface.co/SmilingWolf/wd-vit-tagger-v3/resolve/main/model.onnx" \
        -o "$DEST/wd-vit-tagger-v3.onnx.tmp"
    have="$(hash_file "$DEST/wd-vit-tagger-v3.onnx.tmp")"
    if [[ "$have" != "$WD_SHA" ]]; then
        rm -f "$DEST/wd-vit-tagger-v3.onnx.tmp"
        echo "checksum mismatch for wd-vit-tagger-v3.onnx: got $have, expected $WD_SHA" >&2
        exit 1
    fi
    mv "$DEST/wd-vit-tagger-v3.onnx.tmp" "$DEST/wd-vit-tagger-v3.onnx"
else
    echo "ok wd-vit-tagger-v3.onnx"
fi

if [[ ! -f "$DEST/labels.bin" || ! -f "$DEST/danbooru_tags.csv" ]]; then
    echo "warning: $DEST/labels.bin or danbooru_tags.csv is missing" >&2
fi
