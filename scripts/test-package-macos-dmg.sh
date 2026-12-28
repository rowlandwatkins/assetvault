#!/usr/bin/env bash
# Mount an image, check its layout, and verify a scratch copy of the app.
set -euo pipefail

fail() { printf '%s\n' "$*" >&2; exit 1; }
[[ $# -eq 2 || ( $# -eq 3 && $3 == --launch ) ]] || fail "Usage: $0 <source AssetVault.app> <output.dmg> [--launch]"
[[ $(uname -s) == Darwin ]] || fail 'DMG verification requires macOS.'
[[ -d $1 && -f $2 ]] || fail 'Source app or disk image is missing.'
app=$(cd "$1" && pwd -P)
image="$(cd "$(dirname -- "$2")" && pwd -P)/$(basename -- "$2")"
work=$(mktemp -d "${TMPDIR:-/tmp}/assetvault-dmg-test.XXXXXX")
mount="$work/volume"
attached=false
cleanup() {
    local status=$?
    if $attached && ! /usr/bin/hdiutil detach "$mount"; then
        printf 'Could not detach %s; retained the test directory.\n' "$mount" >&2
        exit 1
    fi
    rm -rf -- "$work"
    return "$status"
}
trap cleanup EXIT
mkdir "$mount" "$work/copied"

/usr/bin/hdiutil verify "$image"
/usr/bin/hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$image"
attached=true
[[ -L $mount/Applications && $(readlink "$mount/Applications") == /Applications ]] || fail 'Missing Applications shortcut.'
[[ -d $mount/PrismVault.app && ! -L $mount/PrismVault.app ]] || fail 'Missing PrismVault.app.'
/usr/bin/ditto "$mount/PrismVault.app" "$work/copied/PrismVault.app"
/usr/bin/codesign --verify --deep --strict "$work/copied/PrismVault.app"

python3 - "$mount" "$app" "$work/copied/PrismVault.app" <<'PY'
import hashlib
import os
import stat
import sys
from pathlib import Path

volume, source, copied = map(Path, sys.argv[1:])
if not os.statvfs(volume).f_flag & os.ST_RDONLY:
    sys.exit('The image did not mount read-only')
# HFS+ may add filesystem service directories; do not count these as payload.
service_paths = {'.fseventsd', '.Spotlight-V100', '.Trashes'}
if {p.name for p in volume.iterdir()} - service_paths != {'PrismVault.app', 'Applications'}:
    sys.exit('Unexpected image contents')


def inventory(root):
    files = {}
    for directory, children, names in os.walk(root, followlinks=False):
        for name in children + names:
            path = Path(directory) / name
            mode = path.lstat().st_mode
            if stat.S_ISREG(mode):
                digest = hashlib.sha256()
                with path.open('rb') as f:
                    for block in iter(lambda: f.read(1024 * 1024), b''):
                        digest.update(block)
                data = digest.hexdigest()
            elif stat.S_ISLNK(mode):
                data = os.readlink(path)
            elif stat.S_ISDIR(mode):
                data = None
            else:
                sys.exit(f'Unexpected file type: {path}')
            files[path.relative_to(root)] = (mode, data)
    return files


expected, actual = inventory(source), inventory(copied)
differences = [str(p) for p in sorted(expected.keys() | actual.keys()) if expected.get(p) != actual.get(p)]
if differences:
    sys.exit('Copied bundle differs: ' + ', '.join(differences[:10]))
print(f'Read-only image, Applications shortcut, strict codesign, and {len(expected)} bundle entries verified.')
PY

if [[ ${3:-} == --launch ]]; then
    /usr/bin/hdiutil detach "$mount"
    attached=false
    mkdir "$work/home"
    : > "$work/stdout"
    : > "$work/stderr"
    # The help path exits before GUI initialization. Use LaunchServices but
    # don't bring a window to the foreground or touch the user's home.
    if ! /usr/bin/open -n -g -j -W -o "$work/stdout" --stderr "$work/stderr" \
        --env "HOME=$work/home" -a "$work/copied/PrismVault.app" --args mcp-stdio --help; then
        grep . "$work/stderr" >&2 || true
        fail 'LaunchServices could not start the copied app.'
    fi
    if ! grep -Fq 'Usage: assetvault mcp-stdio' "$work/stdout"; then
        grep . "$work/stderr" >&2 || true
        fail 'Copied app did not reach the expected entry point.'
    fi
    printf 'LaunchServices started the copied app after the image was ejected.\n'
fi
