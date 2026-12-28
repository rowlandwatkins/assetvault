#!/usr/bin/env bash
# Sign AssetVault.app, libraries first. ASSETVAULT_SIGN_IDENTITY selects a
# "Developer ID Application: …" certificate; without it the app is ad-hoc
# signed, which runs locally but is blocked by Gatekeeper once downloaded.
set -euo pipefail

[[ $# -eq 1 && -d $1/Contents/MacOS ]] || { echo "Usage: $0 <AssetVault.app>" >&2; exit 1; }
app=${1%/}
identity=${ASSETVAULT_SIGN_IDENTITY:--}
options=(--force --sign "$identity")
if [[ $identity == - ]]; then
    echo "▸ Codesigning (ad-hoc)…"
else
    # Notarization requires the hardened runtime and a secure timestamp. No
    # entitlements: every library carries the same Team ID, and playback does
    # not need JIT memory.
    echo "▸ Codesigning (${identity})…"
    options+=(--options runtime --timestamp)
fi

if [[ -d $app/Contents/Frameworks ]]; then
    while IFS= read -r -d '' library; do
        codesign "${options[@]}" "$library"
    done < <(find "$app/Contents/Frameworks" -type f -name '*.dylib' -print0)
fi
codesign "${options[@]}" "$app"
codesign --verify --deep --strict "$app"

if [[ $identity != - ]]; then
    details=$(codesign --display --verbose=2 "$app" 2>&1)
    for required in 'Authority=Developer ID Application' '(runtime)' 'Timestamp='; do
        grep -Fq "$required" <<<"$details" || { echo "✗ Signature lacks: $required" >&2; exit 1; }
    done
fi
