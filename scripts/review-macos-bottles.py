"""Offline provenance checks for the sampled Apple Silicon software playback bundle."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import runpy
import struct
import subprocess
import tarfile
import tempfile
import uuid

ROOT = Path(__file__).resolve().parents[1]
REVIEW = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
LOCK = ROOT / 'docs/macos-bottles.json'
REGISTRY = 'https://ghcr.io/v2/homebrew/core/'
GI = 'gobject-introspection.tar.xz'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checked(path, digest):
    require(not path.is_symlink() and path.is_file() and REVIEW['digest'](path) == digest,
            f'Missing, redirected or modified input: {path.name}')
    return path


def inputs(lock):
    raw = 'https://raw.githubusercontent.com/Homebrew/'
    core = raw + 'homebrew-core/' + lock['core'] + '/'
    brew = raw + 'brew/' + lock['brew'] + '/Library/Homebrew/'
    for name, digest in lock['bottles'].items():
        yield name + '.bottle', REGISTRY + name + '/blobs/sha256:' + digest, digest
    urls = {
        'manifest.json': REGISTRY + 'glib/manifests/sha256:' + lock['inputs']['manifest.json'],
        'glib.rb': core + 'Formula/g/glib.rb',
        'hardcoded-paths.diff': core + 'Patches/glib/hardcoded-paths.diff',
        'LICENSE.txt': core + 'LICENSE.txt',
        GI: 'https://download.gnome.org/sources/gobject-introspection/1.86/gobject-introspection-1.86.0.tar.xz',
    }
    for name, digest in lock['inputs'].items():
        yield name, urls.get(name, brew + name), digest


def cache_inputs(lock, cache, fetch):
    if fetch:
        cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    for name, url, digest in inputs(lock):
        dest = cache / name
        if fetch and not dest.exists() and not dest.is_symlink():
            cmd = ['curl', '-fsSL', '--proto', '=https', '--max-time', '180', '--retry', '2']
            if url.startswith(REGISTRY):
                # Homebrew's anonymous public-bottle token, not a user credential.
                cmd += ['-H', 'Authorization: Bearer QQ==']
                if name == 'manifest.json':
                    cmd += ['-H', 'Accept: application/vnd.oci.image.manifest.v1+json']
            with tempfile.TemporaryDirectory(dir=cache) as tmp:
                path = Path(tmp) / name
                subprocess.run([*cmd, '-o', path, url], check=True)
                dest.hardlink_to(checked(path, digest))
        checked(dest, digest)


def machine_code(data, expected):
    # Only the pinned thin arm64 Mach-O layout, not a general binary validator.
    require(len(data) >= 32 and struct.unpack_from('<II', data) == (0xfeedfacf, 0x100000c),
            'Expected thin arm64 Mach-O')
    count, length = struct.unpack_from('<II', data, 16)
    offset, end = 32, 32 + length
    require(end <= len(data), 'Truncated load commands')
    identities, sections = [], []
    for _ in range(count):
        require(offset + 8 <= end, 'Missing load command')
        kind, size = struct.unpack_from('<II', data, offset)
        require(size >= 8 and offset + size <= end, 'Invalid load command')
        cmd = data[offset:offset + size]
        if kind == 0x1b:  # LC_UUID
            require(size == 24, 'Invalid LC_UUID')
            identities.append(str(uuid.UUID(bytes=cmd[8:])).upper())
        if kind == 0x19 and cmd[8:24].rstrip(b'\0') == b'__TEXT':
            require(size >= 72 and size == 72 + 80 * struct.unpack_from('<I', cmd, 64)[0],
                    'Invalid section count')
            for pos in range(72, size, 80):
                if cmd[pos:pos + 16].rstrip(b'\0') == b'__text':
                    length, start = struct.unpack_from('<QI', cmd, pos + 40)
                    require(start >= end and length and start + length <= len(data), 'Invalid text range')
                    sections.append(sha(data[start:start + length]))
        offset += size
    require(offset == end and identities == [expected] and len(sections) == 1,
            'Unexpected UUID or text section inventory')
    return sections[0]


def bottle_files(path, name, entry):
    prefix = f"{name}/{entry['version']}/"
    wanted = {'.brew/' + name + '.rb', 'sbom.spdx.json', *('lib/' + k for k in entry['libraries'])}
    if name == 'glib':
        wanted.update(('lib/pkgconfig/gio-2.0.pc', 'lib/pkgconfig/glib-2.0.pc'))
    result = {}
    with tarfile.open(path, 'r|gz') as source:
        for member in source:
            key = member.name.removeprefix(prefix)
            if member.name.startswith(prefix) and key in wanted:
                require(member.isfile() and key not in result and 0 < member.size <= 16 << 20,
                        f'Invalid bottle member: {key}')
                result[key] = source.extractfile(member).read()
    require(result.keys() == wanted, f'Incomplete bottle: {name}')
    require(sha(result['.brew/' + name + '.rb']) == entry['formula_sha256'], f'Formula mismatch: {name}')
    package, = json.loads(result['sbom.spdx.json'])['packages']
    require(package['name'] == name and {'algorithm': 'SHA256', 'checksumValue': entry['sha256']}
            in package['checksums'], f'Source mismatch: {name}')
    return result


def replay(archives, files):
    patch = files['core/hardcoded-paths.diff'].replace(b'@@HOMEBREW_PREFIX@@', b'/opt/homebrew')
    glib = ['gio/xdgmime/xdgmime.c', 'girepository/girepository.c', 'glib/gutils.c', 'gio/meson.build']
    sources = REVIEW['texts'](archives / 'glib.tar', glib)
    with tempfile.TemporaryDirectory() as tmp:
        for name, data in sources.items():
            dest = Path(tmp) / name
            dest.parent.mkdir(exist_ok=True, parents=True)
            dest.write_bytes(data)
        subprocess.run(['git', 'apply', '--no-index', '-'], input=patch, cwd=tmp, check=True)
        for name, original in sources.items():
            modified = (Path(tmp) / name).read_bytes()
            if name == 'gio/meson.build':
                marker = b'install_emptydir(glib_giomodulesdir)'
                require(modified.count(marker) == 1, 'Unexpected GIO edit')
                modified = modified.replace(marker, b'')
            else:
                require(b'/opt/homebrew/' in modified and modified != original, 'Missing GLib edit')
            files['replayed/glib/' + name] = modified
    target = 'builds/unix/freetype-config.in'
    original = REVIEW['texts'](archives / 'freetype.tar', [target])[target]
    require(b'%PKG_CONFIG%' in original, 'Missing FreeType placeholder')
    files['replayed/freetype/' + target] = original.replace(b'%PKG_CONFIG%', b'pkg-config')


def collect(args):
    lock = json.loads(LOCK.read_bytes())
    entries = REVIEW['inventory'](True)
    require(set(lock['bottles']) == {n for n, e in entries.items() if 'formula_sha256' in e},
            'Unexpected Homebrew inventory')
    names = set(lock['frameworks'])
    require(names == {k for e in entries.values() for k in e['libraries']} and
            {p.name for p in args.frameworks.glob('*.dylib')} == names | {'libonnxruntime.dylib'},
            'Unexpected Frameworks inventory')
    cache_inputs(lock, args.cache, args.fetch)
    files = {'macos-bottles.json': LOCK.read_bytes()}
    report = {}
    for name, entry in entries.items():
        REVIEW['archive'](name, entry, args.archives, False)
        bottle = {}
        if name in lock['bottles']:
            bottle = bottle_files(args.cache / (name + '.bottle'), name, entry)
            for key, data in bottle.items():
                if not key.endswith('.dylib'):
                    files['bottles/' + name + '/' + key] = data
        for lib, identity in entry['libraries'].items():
            data = checked(args.frameworks / lib, lock['frameworks'][lib]).read_bytes()
            code = machine_code(data, identity)
            report[lib] = {'source': name, 'uuid': identity, 'text_sha256': code,
                           'homebrew_prefix_present': b'/opt/homebrew/' in data}
            if bottle:
                original = bottle['lib/' + lib]
                require(machine_code(original, identity) == code, f'Changed code: {lib}')
                report[lib]['bottle_file_sha256'] = sha(original)
    for key in lock['inputs']:
        if key != GI:
            files['core/' + key] = (args.cache / key).read_bytes()
    manifest = json.loads(files['core/manifest.json'])
    annotations = manifest['annotations']
    require(annotations['org.opencontainers.image.revision'] == lock['core'] and
            manifest['layers'][0]['digest'] == 'sha256:' + lock['bottles']['glib'] and
            json.loads(annotations['sh.brew.tab'])['homebrew_version'].endswith(lock['brew'][:7]),
            'GLib bottle revision mismatch')
    formula = re.sub(rb'  bottle do\n.*?\n  end\n\n', b'', files['core/glib.rb'], count=1, flags=re.S)
    require(formula == files['bottles/glib/.brew/glib.rb'] and lock['inputs'][GI].encode() in formula,
            'GLib recipe or introspection resource changed')
    gio_pc = files['bottles/glib/lib/pkgconfig/gio-2.0.pc']
    glib_pc = files['bottles/glib/lib/pkgconfig/glib-2.0.pc']
    require(b'giomoduledir=${libdir}/gio/modules' in gio_pc and
            b'-L@@HOMEBREW_PREFIX@@/opt/gettext/lib -lintl' in glib_pc and
            b'-I@@HOMEBREW_PREFIX@@/opt/gettext/include' in glib_pc,
            'Expected pkg-config edits not found')
    for key, data in REVIEW['texts'](args.cache / GI, ['COPYING', 'COPYING.GPL', 'COPYING.LGPL']).items():
        files['gobject-introspection/' + key] = data
    replay(args.archives, files)
    files['libraries.json'] = (json.dumps(report, sort_keys=True, indent=2) + '\n').encode()
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('frameworks', 'archives', 'cache', 'out'):
        parser.add_argument('--' + key, type=Path, required=True)
    parser.add_argument('--fetch', action='store_true', help='download missing pinned bottle inputs')
    args = parser.parse_args()
    require(not args.out.exists() and not args.out.is_symlink(), 'Use a new output directory')
    files = collect(args)
    args.out.mkdir(mode=0o700)
    sums = []
    for name, data in sorted(files.items()):
        dest = args.out / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open('xb') as stream:
            stream.write(data)
        sums.append(f'{sha(data)}  {name}\n')
    with (args.out / 'SHA256SUMS').open('x') as stream:
        stream.writelines(sums)
    print(f'{len(files)} evidence files. Retain both caches. Not a rebuilt or cleared distribution.')


if __name__ == '__main__':
    main()
