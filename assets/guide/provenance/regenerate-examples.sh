#!/usr/bin/env bash
# Rebuild and verify the 20 original guide examples. Use a new output directory.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:-/tmp/av-examples-rebuild}"
mkdir -p "$OUT"
cd "$OUT"
python3 "$HERE/generate-examples.py"
python3 "$HERE/update-camera-exif.py"
cp /tmp/06-camera-exif.jpg "$OUT/06-camera-exif.jpg"
if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "18 direct files generated; HEIC/AVIF require macOS sips." >&2
    exit 2
fi
sips -s format heic "$OUT/20-hero.png" --out "$OUT/11-heic-photo.heic"
sips -s format avif "$OUT/20-hero.png" --out "$OUT/12-modern-avif.avif"
python3 "$HERE/build-examples-manifest.py" --check-rebuild "$OUT"
