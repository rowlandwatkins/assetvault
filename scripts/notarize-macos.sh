#!/usr/bin/env bash
# Have Apple notarize a Developer ID-signed .app or .dmg, then attach the ticket
# so it opens offline too. Credentials come from either
#   NOTARY_PROFILE                          (notarytool store-credentials), or
#   NOTARY_KEY, NOTARY_KEY_ID, NOTARY_ISSUER (App Store Connect API key file).
set -euo pipefail

[[ $# -eq 1 && -e $1 ]] || { echo "Usage: $0 <AssetVault.app | image.dmg>" >&2; exit 1; }
item=${1%/}
if [[ -n ${NOTARY_PROFILE:-} ]]; then
    credentials=(--keychain-profile "$NOTARY_PROFILE")
else
    credentials=(--key "${NOTARY_KEY:?}" --key-id "${NOTARY_KEY_ID:?}" --issuer "${NOTARY_ISSUER:?}")
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/assetvault-notary.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
upload=$item
if [[ $item == *.app ]]; then
    upload="$work/upload.zip"
    ditto -c -k --keepParent "$item" "$upload"
fi

echo "▸ Waiting for Apple to notarize ${item##*/}…"
xcrun notarytool submit "$upload" "${credentials[@]}" --wait --timeout 45m \
    --output-format json > "$work/result.json" || true
read -r id status < <(python3 - "$work/result.json" <<'PY'
import json
import sys

try:
    result = json.load(open(sys.argv[1]))
except ValueError:
    result = {}
print(result.get('id', '-'), result.get('status', 'no-answer').replace(' ', '-'))
PY
)
if [[ $status != Accepted ]]; then
    echo "✗ Notarization ended with: $status" >&2
    [[ $id == - ]] || xcrun notarytool log "$id" "${credentials[@]}" >&2 || true
    exit 1
fi

xcrun stapler staple "$item"
xcrun stapler validate "$item"
# Independent of whether this Mac has Gatekeeper switched on.
codesign --verify --strict --check-notarization -R='notarized' "$item"
echo "✓ Notarized ${item##*/}"
