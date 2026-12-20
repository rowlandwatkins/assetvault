"""Stage the experimental MinGW playback DLLs for local tests, never a release."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

# Expected direct and transitive imports of the sampled x64 build. A different
# toolchain may need a *reviewed* change; do not search PATH for missing DLLs.
BUILT = set('''libmpv-2.dll libplacebo-387.dll libass-9.dll libdav1d.dll
libfreetype-6.dll libharfbuzz-0.dll libfribidi-0.dll avcodec-63.dll avfilter-12.dll
avformat-63.dll avutil-61.dll swresample-7.dll swscale-10.dll'''.split())
COMPILER = {'libgcc_s_seh-1.dll', 'libstdc++-6.dll', 'libwinpthread-1.dll'}
SYSTEM = set('''advapi32.dll avrt.dll bcrypt.dll crypt32.dll dwmapi.dll gdi32.dll
imm32.dll kernel32.dll ncrypt.dll ntdll.dll ole32.dll secur32.dll shcore.dll
shell32.dll shlwapi.dll user32.dll uxtheme.dll ws2_32.dll'''.split())


def imports(path):
    try:
        info = subprocess.check_output(['x86_64-w64-mingw32-objdump', '-p', path],
                                       env={**os.environ, 'LC_ALL': 'C'}, text=True)
    except subprocess.CalledProcessError as error:
        raise SystemExit(f'Cannot read PE imports: {path.name}') from error
    names = re.findall(r'^\s*DLL Name: ([^\r\n]+)', info, re.M | re.I)
    if 'file format pei-x86-64' not in info or not names:
        raise SystemExit(f'Expected x64 DLL with imports: {path.name}')
    return sorted({name.lower() for name in names})


def dependencies(names):
    for name in names:
        if name in BUILT | COMPILER:
            yield name
        elif name in SYSTEM:
            continue
        elif not re.fullmatch(r'api-ms-win-(?:crt-[a-z0-9-]+|core-path)-l1-\d+-\d+\.dll', name):
            raise SystemExit(f'Unreviewed Windows import: {name}')


def stage(runtime, toolchain, out):
    if out.exists() or out.is_symlink():
        raise SystemExit(f'Use a new test output directory: {out}')
    actual = {p.name for p in runtime.iterdir() if p.suffix.lower() == '.dll'}
    if actual != BUILT:
        raise SystemExit(f'Unexpected build inventory: {sorted(actual ^ BUILT)}')
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        folder = Path(tmp) / 'playback'
        folder.mkdir()
        todo = {'libmpv-2.dll'}
        records = {}
        while todo:
            name = todo.pop()
            if name in records:
                continue
            source = (toolchain if name in COMPILER else runtime) / name
            if not source.is_file() or source.is_symlink():
                raise SystemExit(f'Missing or redirected DLL: {name}')
            dest = folder / name
            shutil.copyfile(source, dest)
            names = imports(dest)
            todo.update(dependencies(names))
            records[name] = {'imports': names, 'bytes': dest.stat().st_size,
                             'sha256': hashlib.sha256(dest.read_bytes()).hexdigest()}
        if set(records) != BUILT | COMPILER:
            raise SystemExit('Different playback dependency graph; review before staging')
        folder.rename(out)
    print(json.dumps(records, sort_keys=True, indent=2))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('runtime', type=Path, help='private runtime/bin directory')
    parser.add_argument('out', type=Path, help='new test DLL directory')
    parser.add_argument('--toolchain', type=Path, default=Path('/usr/x86_64-w64-mingw32/bin'))
    args = parser.parse_args()
    stage(args.runtime, args.toolchain, args.out)
