"""Build or verify private playback review packets. No downloads, signing or publishing."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import runpy
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
POLICY = ROOT / 'docs/multimedia.json'
WARNING = 'REVIEW ONLY — NOT APPROVED NOTICES OR COMPLETE CORRESPONDING SOURCE'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def regular(path):
    require(not path.is_symlink() and path.is_file() and path.stat().st_size, f'Invalid file: {path.name}')
    return path


def digest(path):
    with regular(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def checked(path, expected):
    require(digest(path) == expected, f'Unreviewed input: {path.name}')
    return path


def encode(data):
    return (json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False) + '\n').encode()


def evidence(folder, pin):
    # The trusted index digest is in the project, never supplied by the packet.
    index = checked(folder / 'SHA256SUMS', pin).read_bytes()
    files = {'SHA256SUMS': index}
    for line in index.decode().splitlines():
        expected, name = line.split('  ', 1)
        path = folder
        for part in name.split('/'):
            require(part not in ('', '.', '..') and '\\' not in part, 'Unsafe evidence path')
            path /= part
            require(not path.is_symlink(), f'Redirected evidence: {name}')
        require(name not in files, f'Duplicate evidence: {name}')
        files[name] = checked(path, expected).read_bytes()
    return files


def runtime(args, policy, sources, files):
    if args.platform == 'macos-private':
        hashes = json.loads(files['docs/playback-private.json'])
        owners = policy['libraries']
        actual = {p.name for p in args.runtime.iterdir()} - {'libonnxruntime.dylib'}
    elif args.platform == 'macos':
        hashes = json.loads(files['docs/macos-bottles.json'])['frameworks']
        owners = {n: list(e['libraries']) for n, e in sources.items()}
        actual = {p.name for p in args.runtime.iterdir()} - {'libonnxruntime.dylib'}
    else:
        report = checked(args.imports, policy['imports']).read_bytes()
        files['imports.json'] = report
        hashes = {k: v['sha256'] for k, v in json.loads(report).items()}
        owners = policy['libraries']
        actual = {p.name for p in args.runtime.iterdir()}
        inventory = (ROOT / 'src/update/windows-playback.txt').read_text().splitlines()
        require(sorted(inventory) == sorted(hashes), 'Updater inventory changed')
    mapped = [lib for group in owners.values() for lib in group]
    require(sorted(mapped) == sorted(hashes) and actual == set(hashes), 'Unexpected runtime inventory')
    for name, expected in hashes.items():
        checked(args.runtime / name, expected)
    return {n: {lib: hashes[lib] for lib in names} for n, names in owners.items()}


def comment(data):
    # Preserve the complete first copyright block, without concatenating code.
    match = re.match(rb'/\*.*?\*/', data, re.S)
    require(match and b'copyright' in match[0].lower(), 'Missing source-file notice')
    return match[0]


def bundled(args, policy, files):
    platform = policy[args.platform]
    for name in ['docs/playback-macos.json', 'scripts/playback-review.py',
                 'scripts/build-playback.sh', 'scripts/playback-repro.py', *platform['build']]:
        files[name] = checked(ROOT / name, policy['pins'][name]).read_bytes()
    for name in ['LICENSE', 'docs/playback-build.md', *platform['instructions']]:
        files[name] = regular(ROOT / name).read_bytes()
    review = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
    mac = args.platform == 'macos'
    sources = review['inventory'](True) if mac else review['windows_inventory']()
    private = args.platform == 'macos-private'
    if private:
        # Shared upstream tarballs only. The libass bottle revision isn't upstream.
        sources['libass']['version'] = sources['libass']['version'].split('_')[0]
    libraries = runtime(args, platform, sources, files)
    if mac:
        # New rebuild input, not a claim about the headers of the original specimen.
        sources['Vulkan-Headers'] = review['windows_inventory']()['Vulkan-Headers']
    proof = {} if private else evidence(args.review, platform['evidence'])
    files.update({'evidence/' + k: v for k, v in proof.items()})
    components = {}

    def add(name, role, version, source, texts, url=None):
        require(name not in components and source in files and texts, f'Incomplete component: {name}')
        paths = []
        for label, data in texts.items():
            path = f'notices/{name}/{label}'
            require(data.decode('utf-8').strip() and b'\0' not in data, f'Invalid notice: {path}')
            files[path] = data
            paths.append(path)
        item = {'role': role, 'version': version, 'libraries': libraries.pop(name, {}),
                'source': source, 'notice_files': sorted(paths), 'review': policy['review'][name]}
        if url:
            item['url'] = url
        components[name] = item

    def archive(filename, path, pin):
        key = 'sources/' + filename
        require(key not in files and Path(filename).name == filename, 'Invalid or duplicate archive name')
        files[key] = checked(path, pin)
        return key

    for name, entry in sources.items():
        filename = entry['source'].split('/')[-1]
        # Codeload paths end in a version, not an archive filename.
        if 'codeload.github.com' in entry['source'] or name == 'brotli':
            filename = f"{name}-{entry['version']}.tar.gz"
        cache = args.extra if mac and name == 'Vulkan-Headers' else args.archives
        key = archive(filename, cache / (name + '.tar'), entry['sha256'])
        texts = review['texts'](files[key], entry['texts'])
        if name == 'freetype':
            texts['CREDIT.txt'] = ('Portions of this software are copyright © 2026 The FreeType '
                                   'Project (https://freetype.org). All rights reserved.\n').encode()
        role = 'build headers' if name == 'Vulkan-Headers' else 'shared runtime'
        add(name, role, entry['version'], key, texts, entry['source'])

    unicode = policy['unicode']
    licence = (checked(args.extra / 'unicode.txt', unicode['sha256']).read_bytes() if mac or private
               else proof['harfbuzz/unicode.txt'])
    require(hashlib.sha256(licence).hexdigest() == unicode['sha256'], 'Changed Unicode notice')
    add('unicode', 'generated data; original inputs outstanding', unicode['version'],
        components['harfbuzz']['source'], {'LICENSE.txt': licence})
    components['unicode']['notice_url'] = unicode['url']
    if mac:
        bottles = json.loads(files['docs/macos-bottles.json'])
        add('homebrew', 'recipe and patch material', bottles['core'], 'evidence/core/glib.rb',
            {'LICENSE.txt': proof['core/LICENSE.txt']})
        gi = 'gobject-introspection.tar.xz'
        key = archive('gobject-introspection-1.86.0.tar.xz', args.extra / gi, bottles['inputs'][gi])
        add('gobject-introspection', 'build resource', '1.86.0', key,
            {n: proof['gobject-introspection/' + n] for n in ('COPYING', 'COPYING.LGPL', 'COPYING.GPL')})
    elif not private:
        toolchain = json.loads(files['docs/windows-toolchain.json'])
        for name, entry in toolchain['sources'].items():
            filename = entry['url'].split('/')[-1]
            key = archive(filename, args.extra / filename, entry['sha256'])
            version = toolchain['packages']['mingw-w64-' + ('gcc' if name == 'gcc' else 'crt')]['version']
            names = ('COPYING3', 'COPYING.RUNTIME') if name == 'gcc' else (
                'COPYING.MinGW-w64/COPYING.MinGW-w64.txt',
                'COPYING.MinGW-w64-runtime/COPYING.MinGW-w64-runtime.txt')
            add(name, 'compiler runtime' if name == 'gcc' else 'CRT and headers', version,
                key, {n: proof[f'{name}/{n}'] for n in names}, entry['url'])
        win = 'mingw/mingw-w64-libraries/winpthreads/'
        credits = {'COPYING': proof[win + 'COPYING']}
        for part in ['include/pthread.h', 'include/pthread_signal.h', 'src/mutex.c',
                     'src/spinlock.c', 'src/libgcc/dll_math.c']:
            credits[part + '.txt'] = comment(proof[win + part])
        add('winpthreads', 'shared runtime', toolchain['packages']['mingw-w64-winpthreads']['version'],
            components['mingw']['source'], credits)
        add('zlib', 'embedded in FreeType', '1.3.1 + ba829a4 with FreeType edits',
            components['freetype']['source'], {'zlib.h.txt': comment(proof['freetype/src/gzip/zlib.h'])})
    require(not libraries, 'Unmapped runtime components')
    for item in components.values():
        if item['role'] in ('shared runtime', 'compiler runtime'):
            require(item['libraries'], 'Runtime component has no library')
    return components


def system_runtime(binary, policy):
    header = subprocess.check_output(['readelf', '-hd', regular(binary).resolve()], text=True,
                                     env={'LC_ALL': 'C', 'PATH': '/usr/bin:/bin'})
    name = policy['external']
    require('Advanced Micro Devices X86-64' in header and f'[{name}]' in header and
            '(RPATH)' not in header and '(RUNPATH)' not in header, 'Expected Linux system libmpv')
    return {'mpv': {'role': 'external', 'soname': name, 'review': policy['review'],
                    'executable_sha256': digest(binary), 'notice_files': [], 'libraries': {}}}


def write_tar(dest, files, inventory):
    # Fixed headers, original compressed source bytes, no extraction or recompression.
    with tarfile.open(dest, 'x:', format=tarfile.USTAR_FORMAT) as output:
        for name, data in sorted(files.items()):
            info = tarfile.TarInfo(name)
            info.mode = 0o755 if name.endswith('.sh') else 0o644
            info.size = data.stat().st_size if isinstance(data, Path) else len(data)
            with (data.open('rb') if isinstance(data, Path) else io.BytesIO(data)) as stream:
                output.addfile(info, stream)
    with tarfile.open(dest, 'r:') as archive:
        for member in archive:
            require(member.isfile() and member.name in inventory, 'Unexpected source member')
            actual = hashlib.file_digest(archive.extractfile(member), 'sha256').hexdigest()
            require(actual == inventory.pop(member.name), f'Changed member: {member.name}')
    require(not inventory, 'Missing source members')


def build(args, dest):
    policy = json.loads(POLICY.read_bytes())
    files = {}
    if args.platform == 'linux':
        components = system_runtime(args.runtime, policy['linux'])
    else:
        files['docs/multimedia.json'] = POLICY.read_bytes()
        files['docs/multimedia.md'] = (ROOT / 'docs/multimedia.md').read_bytes()
        components = bundled(args, policy, files)
    lines = [WARNING, args.platform, *policy['release_blockers']]
    for name, item in sorted(components.items()):
        lines += ['', f"=== {name} {item.get('version', item.get('soname', ''))} ({item['role']}) ===",
                  item['review']]
        for path in item['notice_files']:
            lines += ['', '--- ' + path + ' ---', files[path].decode()]
    files['CANDIDATE_NOTICES.txt'] = ('\n'.join(lines) + '\n').encode()
    inventory = {k: digest(v) if isinstance(v, Path) else hashlib.sha256(v).hexdigest()
                 for k, v in files.items()}
    for item in components.values():
        if 'source' in item:
            item['source_sha256'] = inventory[item['source']]
    files['catalogue.json'] = encode({'schema': policy['schema'], 'platform': args.platform,
                                     'status': 'review-only', 'release_ready': False,
                                     'blockers': policy['release_blockers'],
                                     'components': components, 'members_sha256': inventory})
    for name in ('CANDIDATE_NOTICES.txt', 'catalogue.json'):
        (dest / name).write_bytes(files[name])
    if args.platform != 'linux':
        inventory['catalogue.json'] = hashlib.sha256(files['catalogue.json']).hexdigest()
        write_tar(dest / 'REVIEW-SOURCES.tar', files, inventory.copy())
    sums = ''.join(f'{digest(p)}  {p.name}\n' for p in sorted(dest.iterdir()))
    (dest / 'SHA256SUMS').write_text(sums, encoding='utf-8')


def compare(expected, supplied):
    require(supplied.is_dir() and not supplied.is_symlink(), 'Invalid packet directory')
    require({p.name for p in expected.iterdir()} == {p.name for p in supplied.iterdir()},
            'Unexpected packet inventory')
    # Report the changed payload, not just the regenerated checksum list.
    for path in sorted(expected.iterdir(), key=lambda p: (p.name == 'SHA256SUMS', p.name)):
        checked(supplied / path.name, digest(path))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--verify', action='store_true')
    platforms = parser.add_subparsers(dest='platform', required=True)
    for platform in ('linux', 'macos', 'macos-private', 'windows'):
        cmd = platforms.add_parser(platform)
        keys = ['runtime']
        if platform != 'linux':
            keys += ['archives', 'extra']
        if platform in ('macos', 'windows'):
            keys.append('review')
        if platform == 'windows':
            keys.append('imports')
        for key in keys:
            cmd.add_argument('--' + key, type=Path, required=True)
    args = parser.parse_args()
    if args.verify:
        with tempfile.TemporaryDirectory() as tmp:
            build(args, Path(tmp))
            compare(Path(tmp), args.out)
    else:
        args.out.mkdir(mode=0o700)
        build(args, args.out)
    print(args.platform, 'verified' if args.verify else 'prepared', '—', WARNING)


if __name__ == '__main__':
    main()
