#!/usr/bin/env bash
# Build PrismVault for the Mac App Store, in a staged copy under target/.
#
#   scripts/build-app-store.sh [debug]
#
# Without credentials the app is ad-hoc signed: it runs in the sandbox on this
# Mac, for testing. For an upload, set all three:
#   ASSETVAULT_STORE_IDENTITY   "Apple Distribution: …"
#   ASSETVAULT_STORE_INSTALLER  "3rd Party Mac Developer Installer: …"
#   ASSETVAULT_STORE_PROFILE    path to the Mac App Store provisioning profile
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
profile=release
[[ ${1:-} != debug ]] || profile=debug
stage="$root/target/app-store/src"
identity=${ASSETVAULT_STORE_IDENTITY:--}
if [[ $identity != - ]]; then
    : "${ASSETVAULT_STORE_INSTALLER:?}" "${ASSETVAULT_STORE_PROFILE:?}"
fi

mkdir -p "$stage"
rsync -a --delete --exclude /target --exclude /.git "$root/" "$stage/"
version=$(sed -n '/^name = "gpui_platform_macos"$/{n;s/^version = "\(.*\)"/\1/p;}' Cargo.lock)
cargo fetch --locked --quiet
crate=$(find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -maxdepth 2 -name "gpui_platform_macos-$version" | head -1)
[[ -d $crate ]] || { echo "✗ gpui_platform_macos $version is not in the Cargo registry" >&2; exit 1; }
python3 scripts/patch-app-store-toolkit.py "$crate" "$stage/toolkit"
printf '\n[patch.crates-io]\ngpui_platform_macos = { path = "toolkit" }\n' >> "$stage/Cargo.toml"

hash=${ASSETVAULT_BUILD_HASH:-$(git rev-parse --short=7 HEAD 2>/dev/null || echo unknown)}
(cd "$stage" && ASSETVAULT_APP_STORE=1 ASSETVAULT_BUILD_HASH="$hash" bash build-app.sh "$profile")
python3 - "$root/Cargo.lock" "$stage/Cargo.lock" <<'PY'
import sys


def packages(path):
    found = {}
    for block in open(path).read().split('[[package]]')[1:]:
        fields = dict(line.split(' = ', 1) for line in block.splitlines() if ' = ' in line)
        found[fields['name'], fields['version']] = fields.get('checksum')
    return found


before, after = packages(sys.argv[1]), packages(sys.argv[2])
changed = {key[0] for key in before.keys() | after.keys() if before.get(key, 0) != after.get(key, 0)}
if changed != {'"gpui_platform_macos"'}:
    sys.exit(f'Dependencies changed while building: {sorted(changed)}')
PY

out="$root/target/app-store"
app="$out/PrismVault.app"
rm -rf "$app" "$out/PrismVault.pkg"
ditto "$stage/target/AssetVault.app" "$app"
binary="$app/Contents/MacOS/assetvault"
if strings - "$binary" | grep -E '^(_zoomFill:|_windowRestorationOptions|_opaqueRectForWindowMoveWhenInTitlebar|_windowResizeNorth.*Cursor)$'; then
    echo '✗ Private API names are still in the app' >&2
    exit 1
fi

entitlements="$out/entitlements.plist"
cp packaging/macos-app-store.entitlements "$entitlements"
if [[ $identity != - ]]; then
    cp "$ASSETVAULT_STORE_PROFILE" "$app/Contents/embedded.provisionprofile"
    # The identifiers must match the profile exactly.
    security cms -D -i "$ASSETVAULT_STORE_PROFILE" > "$out/profile.plist"
    for key in com.apple.application-identifier com.apple.developer.team-identifier; do
        value=$(/usr/libexec/PlistBuddy -c "Print :Entitlements:$key" "$out/profile.plist")
        /usr/libexec/PlistBuddy -c "Add :$key string $value" "$entitlements"
    done
else
    # Ad-hoc signatures have no team, so libraries cannot be matched to the app.
    /usr/libexec/PlistBuddy -c 'Add :com.apple.security.cs.disable-library-validation bool true' "$entitlements"
fi
xattr -cr "$app"
find "$app/Contents/Frameworks" -name '*.dylib' -exec codesign --force --sign "$identity" {} \;
codesign --force --sign "$identity" --entitlements "$entitlements" "$app"
codesign --verify --deep --strict "$app"
if [[ $identity != - ]]; then
    productbuild --component "$app" /Applications --sign "$ASSETVAULT_STORE_INSTALLER" "$out/PrismVault.pkg"
    pkgutil --check-signature "$out/PrismVault.pkg"
fi
echo "✓ $app ($(du -sh "$app" | cut -f1 | tr -d ' '))"
