"""Prepare evidence for review, not a redistribution package. Python 3.11+."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / 'docs/playback-macos.json'
SOFTWARE = ROOT / 'docs/playback-software.json'


def inventory(software):
    sources = json.loads(LOCK.read_text())
    if not software:
        return sources
    # Same upstream libplacebo archive, now built locally rather than by Brew.
    for key in ('formula_sha256', 'formula_license'):
        del sources['libplacebo'][key]
    identities = json.loads(SOFTWARE.read_text())
    for package, entry in list(sources.items()):
        if package in ('little-cms2', 'shaderc', 'vulkan-loader') or entry.get('resource_of') == 'shaderc':
            del sources[package]
            continue
        for name, previous in entry['libraries'].items():
            current = identities.pop(name)
            if 'formula_sha256' in entry and previous != current:
                raise SystemExit(f'Review changed Homebrew input: {name}')
            entry['libraries'][name] = current
    if identities:
        raise SystemExit(f'Unmapped libraries: {sorted(identities)}')
    return sources


def windows_inventory():
    # Only the original source pins and texts are shared with the Mac specimen.
    lock = json.loads(LOCK.read_text())
    sources = {name: {key: lock[name][key] for key in ('version', 'source', 'sha256', 'texts')}
               for name in ('mpv', 'ffmpeg', 'libplacebo', 'dav1d', 'freetype', 'fribidi',
                            'harfbuzz', 'libass')}
    sources['Vulkan-Headers'] = {
        'version': 'vulkan-sdk-1.4.363.0',
        'source': 'https://codeload.github.com/KhronosGroup/Vulkan-Headers/tar.gz/refs/tags/vulkan-sdk-1.4.363.0',
        'sha256': '4a078be12bef21cfebc09d878b77a63cff9d68f899254a0b00d0e37ef73e7f7e',
        'texts': ['LICENSE.md', 'LICENSES/Apache-2.0.txt', 'LICENSES/MIT.txt'],
    }
    return sources


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def verify_app(app, sources, cellar):
    folder = app / 'Contents/Frameworks'
    libraries = {name: identity for entry in sources.values()
                 for name, identity in entry.get('libraries', {}).items()}
    if {f.name for f in folder.iterdir()} != set(libraries) | {'libonnxruntime.dylib'}:
        raise SystemExit('Unexpected experimental Frameworks inventory')
    subprocess.run(['codesign', '--verify', '--deep', '--strict', app], check=True)
    formulas = {}
    for package, entry in sources.items():
        keg = cellar / package / entry['version']
        if 'formula_sha256' in entry:
            formula = keg / '.brew' / (package + '.rb')
            data = formula.read_bytes()
            formulas[formula.name] = data
            if hashlib.sha256(data).hexdigest() != entry['formula_sha256'] or entry['sha256'].encode() not in data:
                raise SystemExit(f'Unexpected formula: {package}')
        for name, identity in entry.get('libraries', {}).items():
            paths = [folder / name]
            if 'formula_sha256' in entry:
                paths.append(keg / 'lib' / name)
            for path in paths:
                result = subprocess.check_output(['dwarfdump', '--uuid', path], text=True)
                if re.findall(r'UUID: ([0-9A-F-]+)', result) != [identity]:
                    raise SystemExit(f'Build UUID mismatch: {name}')
    print(f'Matched {len(libraries)} playback build UUIDs and {len(formulas)} installed formulae')
    return formulas


def archive(name, entry, cache, fetch):
    path = cache / (name + '.tar')
    if not path.exists() and fetch:
        with tempfile.TemporaryDirectory(dir=cache) as tmp:
            candidate = Path(tmp) / 'archive'
            subprocess.run(['curl', '--proto', '=https', '--proto-redir', '=https', '-fsSL',
                            '--retry', '2', '--max-time', '300', '--output', candidate,
                            entry['source']], check=True)
            if digest(candidate) != entry['sha256']:
                raise SystemExit(f'Unexpected download: {name}')
            path.hardlink_to(candidate)
    if path.is_symlink() or not path.is_file() or digest(path) != entry['sha256']:
        raise SystemExit(f'Missing or changed source: {name}. Use a fresh cache with --fetch.')
    return path


def texts(path, wanted):
    # Never extract archive paths, follow links, or run upstream build scripts.
    found = {}
    with tarfile.open(path, 'r|*') as source:
        for member in source:
            name = member.name.partition('/')[2]
            if name not in wanted:
                continue
            if name in found or not member.isfile() or not 0 < member.size <= 1024 * 1024:
                raise SystemExit(f'Invalid notice: {path.name}/{name}')
            found[name] = source.extractfile(member).read()
    if set(found) != set(wanted):
        raise SystemExit(f'Missing notices: {path.name} {set(wanted) - found.keys()}')
    return found


def prepare(sources, out, fetch, formulas):
    out.mkdir(parents=True, exist_ok=True)
    cache = out / 'archives'
    cache.mkdir(exist_ok=True)
    if cache.is_symlink() or (out / 'review').exists():
        raise SystemExit('Use a private directory without an existing review')
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp) / 'review'
        stage.mkdir()
        if formulas:
            (stage / 'formulae').mkdir()
            for name, data in formulas.items():
                (stage / 'formulae' / name).write_bytes(data)
        for name, entry in sources.items():
            path = archive(name, entry, cache, fetch)
            for key, data in texts(path, entry['texts']).items():
                dest = stage / 'texts' / name / key
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
        (stage / 'selected-sources.json').write_text(
            json.dumps(sources, indent=2, sort_keys=True) + '\n', encoding='utf-8')
        for file in (LOCK, SOFTWARE, ROOT / 'docs/playback-build.md', ROOT / 'docs/playback-review.md',
                     ROOT / 'scripts/build-playback.sh', ROOT / 'scripts/test-playback.py',
                     ROOT / 'scripts/mpv-0.42.0-coreaudio.patch', ROOT / 'scripts/playback-review.py',
                     ROOT / 'scripts/playback-bundle.py', ROOT / 'build-app.sh',
                     ROOT / 'scripts/sign-macos-app.sh',
                     ROOT / 'docs/playback-windows.md', ROOT / 'scripts/mingw64.ini',
                     ROOT / 'scripts/playback-mingw.sh', ROOT / 'scripts/playback-pe.py'):
            dest = stage / file.relative_to(ROOT)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, dest)
        files = sorted(f for f in stage.rglob('*') if f.is_file())
        checks = [f'{digest(f)}  {f.relative_to(stage)}\n' for f in files]
        (stage / 'SHA256SUMS').write_text(''.join(checks), encoding='utf-8')
        stage.rename(out / 'review')
    print(f'{len(sources)} verified archives; review only, not complete corresponding source')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app', type=Path, help='check the recorded Mac specimen, not a rebuild')
    profile = parser.add_mutually_exclusive_group()
    profile.add_argument('--software', action='store_true', help='use the reduced libplacebo specimen')
    profile.add_argument('--windows', action='store_true', help='use the Windows source subset')
    parser.add_argument('--cellar', type=Path, default=Path('/opt/homebrew/Cellar'))
    parser.add_argument('--out', type=Path, help='private source and evidence directory')
    parser.add_argument('--fetch', action='store_true', help='download missing pinned archives')
    args = parser.parse_args()
    if not (args.app or args.out) or (args.fetch and not args.out):
        parser.error('specify --app or --out; --fetch requires --out')
    if args.windows and args.app:
        parser.error('--app checks Mac specimens only')
    sources = windows_inventory() if args.windows else inventory(args.software)
    formulas = verify_app(args.app, sources, args.cellar) if args.app else {}
    if args.out:
        prepare(sources, args.out, args.fetch, formulas)
