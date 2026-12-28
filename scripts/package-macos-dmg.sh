#!/usr/bin/env bash
# Wrap a signed, complete AssetVault.app in a read-only drag-and-drop image.
set -euo pipefail

fail() { printf '%s\n' "$*" >&2; exit 1; }
[[ $# -eq 2 ]] || fail "Usage: $0 <AssetVault.app> <output.dmg>"
[[ $(uname -s) == Darwin ]] || fail 'DMG packaging requires macOS.'

app=${1%/}
[[ ${app##*/} == AssetVault.app && -d $app && ! -L $app ]] || fail 'Expected a real AssetVault.app bundle.'
app=$(cd "$app" && pwd -P)
[[ $2 == *.dmg ]] || fail 'The output path must end in .dmg.'
output_dir=$(cd "$(dirname -- "$2")" && pwd -P)
output="$output_dir/$(basename -- "$2")"
case "$output" in "$app"/*) fail 'The output must be outside the app bundle.' ;; esac
[[ ! -e $output && ! -L $output ]] || fail "Output already exists: $output"

plist="$app/Contents/Info.plist"
[[ $(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$plist") == me.rowlandwatkins.prismvault.direct ]] || fail 'Unexpected bundle identifier.'
[[ -x $app/Contents/MacOS/assetvault ]] || fail 'Missing AssetVault executable.'
for required in \
    Frameworks/libonnxruntime.dylib \
    Resources/LICENSE Resources/THIRD_PARTY_NOTICES.txt \
    Resources/faces/face_detection_yunet_2026may.onnx \
    Resources/faces/face_recognition_sface_2021dec_int8.onnx \
    Resources/tags/vision_model_fp16.onnx \
    Resources/tags/wd-vit-tagger-v3.onnx \
    Resources/tags/labels.bin Resources/tags/danbooru_tags.csv; do
    [[ -f $app/Contents/$required && -s $app/Contents/$required ]] || fail "Incomplete app bundle: $required"
done
/usr/bin/codesign --verify --deep --strict "$app"

# Keep the image on the destination filesystem so it can be published with
# a no-replace hard link only after creation and verification have succeeded.
work=$(mktemp -d "$output_dir/.assetvault-dmg.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/payload"
# Finder shows the file name, so install under the product name. The updater
# accepts any name, and the name is not part of the signature.
/usr/bin/ditto "$app" "$work/payload/PrismVault.app"
ln -s /Applications "$work/payload/Applications"
/usr/bin/hdiutil create -volname PrismVault -fs HFS+ -format UDZO \
    -srcfolder "$work/payload" "$work/AssetVault.dmg"
/usr/bin/hdiutil verify "$work/AssetVault.dmg"
if [[ -n ${ASSETVAULT_SIGN_IDENTITY:-} ]]; then
    /usr/bin/codesign --sign "$ASSETVAULT_SIGN_IDENTITY" --timestamp "$work/AssetVault.dmg"
fi
python3 - "$work/AssetVault.dmg" "$output" <<'PY'
import os
import sys

os.link(sys.argv[1], sys.argv[2])
PY
printf 'Built %s\n' "$output"
