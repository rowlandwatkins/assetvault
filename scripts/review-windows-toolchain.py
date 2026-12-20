"""Reconcile the sampled Windows playback toolchain. Review only, not release staging."""

import argparse
import bz2
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / 'docs/windows-toolchain.json'
REVIEW = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
COMPILER = runpy.run_path(str(ROOT / 'scripts/playback-pe.py'))['COMPILER']
WIN = 'mingw-w64-libraries/winpthreads/'
NOTICES = ['COPYING.MinGW-w64/COPYING.MinGW-w64.txt',
           'COPYING.MinGW-w64-runtime/COPYING.MinGW-w64-runtime.txt']
SELECTION = {
    'gcc': ['COPYING3', 'COPYING.RUNTIME', 'libgcc/libgcc2.c',
            'libgcc/config/i386/enable-execute-stack-mingw32.c',
            'libstdc++-v3/include/bits/stl_vector.h', 'libstdc++-v3/src/c++11/thread.cc'],
    'mingw': NOTICES + [WIN + path for path in (
        'COPYING', 'Makefile.am', 'include/pthread.h', 'include/pthread_signal.h',
        'src/mutex.c', 'src/spinlock.c', 'src/libgcc/dll_math.c', 'src/version.rc')],
    'freetype': ['src/gzip/zlib.h', 'src/gzip/README.freetype', 'src/gzip/patches/freetype-zlib.diff'],
    'harfbuzz': ['src/ms-use/COPYING', 'src/hb-ucd-table.hh', 'src/gen-ucd-table.py',
                 'src/update-unicode-tables.make', 'src/hb-ot-shaper-use-table.hh',
                 'src/hb-unicode-emoji-table.hh', 'src/hb-ot-tag-table.hh'],
}


def checked(path, digest):
    if path.is_symlink() or not path.is_file() or REVIEW['digest'](path) != digest:
        raise ValueError(f'Missing, redirected or altered file: {path.name}')
    return path


def cached(args, name, url, digest):
    path = args.cache / name
    if args.fetch and not path.exists() and not path.is_symlink():
        with tempfile.NamedTemporaryFile(dir=args.cache) as tmp:
            subprocess.run(['curl', '-fsSL', '--proto', '=https', '--max-time', '600', url],
                           stdout=tmp, check=True)
            os.link(checked(Path(tmp.name), digest), path)
    return checked(path, digest)


def verify(gpg, archive, signature, expected):
    result = subprocess.run([*gpg, '--status-fd', '1', '--verify', signature, archive],
                            capture_output=True, text=True, check=True)
    statuses = [s.split() for s in result.stdout.splitlines() if s.startswith('[GNUPG:] ')]
    if ([s[-1] for s in statuses if s[1] == 'VALIDSIG'] != [expected]
            or any(s[1] in {'REVKEYSIG', 'EXPKEYSIG', 'EXPSIG'} for s in statuses)):
        raise ValueError(f'Unexpected or expired signer: {archive.name}')


def signed(args, gpg, url, entry):
    name = url.rsplit('/', 1)[1]
    archive = cached(args, name, url, entry['sha256'])
    signature = cached(args, name + '.sig', url + '.sig', entry['signature_sha256'])
    verify(gpg, archive, signature, entry['signer'])
    return archive


def member(archive, name):
    return subprocess.check_output(['bsdtar', '-xOf', archive, name])


def package(args, gpg, name, entry, sources, notices):
    url = f'https://archive.archlinux.org/packages/m/{name}/' + entry['archive']
    archive = signed(args, gpg, url, entry)
    recipe = cached(args, name + '.PKGBUILD', entry['recipe'], entry['recipe_sha256']).read_bytes()
    info = member(archive, '.BUILDINFO')
    for field, value in [('pkgname', name), ('pkgver', entry['version']),
                         ('pkgbuild_sha256sum', hashlib.sha256(recipe).hexdigest())]:
        if f'{field} = {value}'.encode() not in info.splitlines():
            raise ValueError(f'Wrong build metadata: {name}/{field}')
    if sources[entry['source']].encode() not in recipe:
        raise ValueError(f'Original source mismatch: {name}')
    files = {f'{name}/PKGBUILD': recipe, f'{name}/BUILDINFO': info}
    if entry['source'] == 'mingw':
        for path in NOTICES:
            if member(archive, f'usr/share/licenses/{name}/{Path(path).name}') != notices[path]:
                raise ValueError(f'Unexpected package notice: {name}/{path}')
    for dll, digest in entry['dlls'].items():
        candidate = checked(args.dlls / dll, digest)
        if candidate.read_bytes() != member(archive, 'usr/x86_64-w64-mingw32/bin/' + dll):
            raise ValueError(f'Not the packaged runtime: {dll}')
    return files


def select_sources(archive, paths):
    if archive.suffix != '.bz2':
        return REVIEW['texts'](archive, paths)
    # MinGW's release tar uses concatenated bzip2 streams. Python tarfile's
    # streaming decompressor stops at the first one; BZ2File reads them all.
    with bz2.open(archive) as source, tempfile.NamedTemporaryFile() as tmp:
        shutil.copyfileobj(source, tmp)
        tmp.flush()
        return REVIEW['texts'](Path(tmp.name), paths)


def collect(args, gpg):
    lock = json.loads(LOCK.read_bytes())
    names = [dll for entry in lock['packages'].values() for dll in entry['dlls']]
    if sorted(names) != sorted(COMPILER):
        raise ValueError('Playback and compiler inventories disagree')
    for entry in lock['packages'].values():
        for dll, digest in entry['dlls'].items():
            checked(args.dlls / dll, digest)
    files = {LOCK.name: LOCK.read_bytes()}
    sources = {}
    keys = [args.keyring.resolve(strict=True)]
    for entry in lock['sources'].values():
        keys.append(cached(args, entry['signer'] + '.asc', entry['key_url'], entry['key_sha256']))
    subprocess.run([*gpg, '--quiet', '--import', *keys], check=True)
    for name, entry in lock['sources'].items():
        archive = signed(args, gpg, entry['url'], entry)
        with archive.open('rb') as stream:
            sources[name] = hashlib.file_digest(stream, 'sha512').hexdigest()
        selected = select_sources(archive, SELECTION[name])
        files.update({f'{name}/{path}': data for path, data in selected.items()})
    notices = {path: files['mingw/' + path] for path in NOTICES}
    for name, entry in lock['packages'].items():
        files.update(package(args, gpg, name, entry, sources, notices))
    playback = REVIEW['windows_inventory']()
    for name in ('freetype', 'harfbuzz'):
        source = checked(args.playback / (name + '.tar'), playback[name]['sha256'])
        selected = REVIEW['texts'](source, SELECTION[name])
        files.update({f'{name}/{path}': data for path, data in selected.items()})
    files['harfbuzz/unicode.txt'] = cached(
        args, 'unicode.txt', 'https://www.unicode.org/license.txt',
        'e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96').read_bytes()
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ('dlls', 'cache', 'playback', 'out'):
        parser.add_argument('--' + option, type=Path, required=True)
    parser.add_argument('--keyring', type=Path, default=Path('/usr/share/pacman/keyrings/archlinux.gpg'))
    parser.add_argument('--fetch', action='store_true', help='download missing pinned public inputs')
    args = parser.parse_args()
    if args.out.exists() or args.out.is_symlink():
        parser.error('Use a new output directory')
    if args.fetch:
        args.cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as home:
        files = collect(args, ['gpg', '--no-options', '--homedir', home, '--batch',
                               '--no-auto-key-retrieve', '--no-autostart'])
    args.out.mkdir(mode=0o700)
    sums = []
    for name, data in sorted(files.items()):
        dest = args.out / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open('xb') as stream:
            stream.write(data)
        sums.append(f'{hashlib.sha256(data).hexdigest()}  {name}\n')
    with (args.out / 'SHA256SUMS').open('x') as stream:
        stream.writelines(sums)
    print(f'{len(files)} review files; retain the verified caches separately. Not release notices.')


if __name__ == '__main__':
    main()
