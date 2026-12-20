"""Select and check only the opt-in macOS playback experiment (before signing)."""
import re
import subprocess
import sys
from pathlib import Path


def output(*args):
    return subprocess.check_output(args, text=True)


def loads(binary):
    # Inspect load commands, not the dylib's own LC_ID_DYLIB.
    for command in output('otool', '-l', binary).split('Load command ')[1:]:
        match = re.search(r'\bcmd (LC_\w+)\n', command)
        if not match:
            raise SystemExit(f'Unrecognised load command in {binary}')
        kind = match[1]
        if kind == 'LC_RPATH' or (kind.endswith('_DYLIB') and kind != 'LC_ID_DYLIB'):
            path = re.search(r'\n\s*(?:path|name) (.+) \(offset \d+\)', command)
            if not path:
                raise SystemExit(f'Cannot inspect {kind} in {binary}')
            yield kind, path[1]


def select(exe, lib):
    if 'dynamically looked up' in output('nm', '-m', lib / 'libmpv.2.dylib'):
        raise SystemExit('Unresolved flat-namespace symbols in libmpv')
    original, = [name for _, name in loads(exe) if name.endswith('/libmpv.2.dylib')]
    subprocess.run(['install_name_tool', '-change', original, lib / 'libmpv.2.dylib', exe], check=True)


def uuids(binary):
    return re.findall(r'UUID: ([0-9A-Fa-f-]+)', output('dwarfdump', '--uuid', binary))


def check(exe, lib):
    frameworks = exe.parents[1] / 'Frameworks'
    files = {f.name: f for f in frameworks.glob('*.dylib')}
    local = '@executable_path/../Frameworks/'
    for binary in [exe, *files.values()]:
        if binary.is_symlink() or not binary.is_file():
            raise SystemExit(f'Unexpected library: {binary}')
        for kind, path in list(loads(binary)):
            if kind == 'LC_RPATH':
                if path.rstrip('/') not in (local.rstrip('/'), '@loader_path'):
                    subprocess.run(['install_name_tool', '-delete_rpath', path, binary], check=True)
            elif not path.startswith(('/System/Library/', '/usr/lib/')):
                if binary.name.startswith('libplacebo.'):
                    raise SystemExit(f'Unexpected libplacebo dependency: {path}')
                if not path.startswith(local) or path[len(local):] not in files:
                    raise SystemExit(f'Unresolved dependency: {binary.name}: {path}')
    # Bundling changes load commands and signatures. Compare Mach-O build UUIDs,
    # not file hashes. This checks selection, not authenticity or licensing.
    stems = ('mpv', 'placebo', 'avcodec', 'avfilter', 'avformat', 'avutil', 'swscale', 'swresample')
    for stem in stems:
        matches = [f for name, f in files.items() if name.startswith(f'lib{stem}.')]
        if len(matches) != 1:
            raise SystemExit(f'Expected one bundled lib{stem}, got {len(matches)}')
        bundled = matches[0]
        source = lib / f'lib{stem}.dylib'
        expected = uuids(source)
        if not expected or uuids(bundled) != expected:
            raise SystemExit(f'Wrong playback library: {bundled}')
    print(f'Checked {len(files)} bundled libraries and {len(stems)} experimental build identities')


if __name__ == '__main__':
    _, mode, app, prefix = sys.argv
    {'select': select, 'check': check}[mode](Path(app) / 'Contents/MacOS/assetvault', Path(prefix) / 'lib')
