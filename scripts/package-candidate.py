"""Local packaging rehearsal. No signing, release manifest or installation."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import stat
import subprocess
import tarfile
import tempfile
import zipfile

SCRIPTS = Path(__file__).resolve().parent
ROOT = SCRIPTS.parent
REVIEW = runpy.run_path(str(SCRIPTS / 'playback-review.py'))
PE = runpy.run_path(str(SCRIPTS / 'playback-pe.py'))
NOTICES = runpy.run_path(str(SCRIPTS / 'package-notices.py'))
MODELS = {
    'tags/vision_model_fp16.onnx': 'fe9ad8020a6d3d98d394c9be8f07064066135fc2f87ec11692de0b677c0ac4db',
    'tags/wd-vit-tagger-v3.onnx': '35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6',
    'faces/face_detection_yunet_2026may.onnx': 'ebafce4e3c118d6554634be5c27ab333b4c047a9a8c3faf1d7cf93101c22f0f0',
    'faces/face_recognition_sface_2021dec_int8.onnx': '2b0e941e6f16cc048c20aee0c8e31f569118f65d702914540f7bfdc14048d78a',
}
RESOURCES = [*MODELS, 'faces/README.md', 'faces/NOTICES.md', 'faces/licenses/yunet-LICENSE.txt',
             'faces/licenses/sface-LICENSE.txt', 'tags/README.md', 'tags/labels.bin', 'tags/labels.txt',
             'tags/danbooru_tags.csv', 'tags/licenses/wd-vit-tagger-v3-LICENSE.txt']
DESKTOP = b'''[Desktop Entry]
Type=Application
Name=AssetVault
Exec=assetvault
Icon=assetvault
Terminal=false
Categories=Graphics;Photography;Viewer;
'''


def require(ok, message):
    if not ok:
        raise ValueError(message)


def regular(path):
    require(not path.is_symlink() and path.is_file() and path.stat().st_size, f'Invalid input: {path}')
    return path


def digest(path):
    return REVIEW['digest'](regular(path))


def tree(folder):
    require(folder.is_dir() and not folder.is_symlink(), f'Invalid directory: {folder}')
    result = {}
    for file in folder.rglob('*'):
        require(not file.is_symlink(), f'Linked input: {file}')
        if not file.is_dir():
            result[file.relative_to(folder).as_posix()] = regular(file)
    return result


def windows(args):
    dlls = tree(args.dlls)
    records = json.loads(regular(args.imports).read_text())
    require(set(dlls) == set(records) == PE['BUILT'] | PE['COMPILER'], 'Wrong DLL inventory')
    require('libmpv-2.dll' in PE['imports'](regular(args.binary)), 'Missing libmpv import')
    reached = set()
    pending = {'libmpv-2.dll'}
    while pending:
        name = pending.pop()
        if name not in reached:
            reached.add(name)
            pending.update(PE['dependencies'](records[name]['imports']))
    require(reached == set(dlls), 'Unreachable playback DLLs')
    for name, path in dlls.items():
        imports = PE['imports'](path)
        list(PE['dependencies'](imports))  # reject unknown imports
        require(records[name] == dict(bytes=path.stat().st_size, sha256=digest(path), imports=imports),
                f'Changed playback DLL: {name}')
    require(digest(args.ort) == '348c3d29d6995eee37e3451825eaddb7ea7400be3afda6ca2286b12bc775f042',
            'Unexpected Windows ONNX Runtime')
    return {'assetvault.exe': args.binary, 'onnxruntime.dll': args.ort, **dlls}


def check_private_graph(app, names, loads):
    local = '@executable_path/../Frameworks/'
    executable = app / 'Contents/MacOS/assetvault'
    pending = [executable]
    visited = set()
    while pending:
        binary = pending.pop()
        if binary in visited:
            continue
        visited.add(binary)
        for kind, path in loads(binary):
            if kind == 'LC_RPATH':
                require(path.rstrip('/') in (local.rstrip('/'), '@loader_path'), 'Unexpected Mac RPATH')
            elif not path.startswith(('/usr/lib/', '/System/Library/')):
                name = path.removeprefix(local)
                require(path.startswith(local) and name in names and
                        (binary != executable or name == 'libmpv.2.dylib'),
                        f'Unexpected Mac dependency: {path}')
                pending.append(app / 'Contents/Frameworks' / name)
    require(len(visited) == len(names) + 1, 'Unreachable playback library')


def private_frameworks(app):
    policy = json.loads((ROOT / 'docs/multimedia.json').read_bytes())
    lock = 'docs/playback-private.json'
    require(digest(ROOT / lock) == policy['pins'][lock], 'Changed private inventory')
    hashes = json.loads((ROOT / lock).read_bytes())
    names = [name for group in policy['macos-private']['libraries'].values() for name in group]
    require(len(names) == 13 and sorted(names) == sorted(hashes), 'Wrong private playback inventory')
    folder = app / 'Contents/Frameworks'
    ort = 'libonnxruntime.dylib'
    require({p.name for p in folder.iterdir()} == set(hashes) | {ort}, 'Unexpected private Frameworks')
    for name, pin in hashes.items():
        require(digest(folder / name) == pin, f'Changed private library: {name}')
    require(digest(folder / ort) == '2767064106b7a7d22a04e6afdc5fe323be68b5a34ce45757e0134d8c7695ead8',
            'Unexpected Mac ONNX Runtime')
    loads = runpy.run_path(str(SCRIPTS / 'playback-bundle.py'))['loads']
    check_private_graph(app, hashes, loads)
    subprocess.run(['codesign', '--verify', '--deep', '--strict', app], check=True)
    return set(hashes)


def inputs(args):
    shared = {name: ROOT / 'assets' / name for name in RESOURCES}
    shared.update({'LICENSE': ROOT / 'LICENSE', 'SOURCE-OFFER.md': ROOT / 'SOURCE-OFFER.md',
                   NOTICES['NOTICE']: NOTICES['notices']()})
    formulas = {}
    sources = {}
    prefix = ''
    if args.platform in ('macos', 'macos-private'):
        actual = tree(args.app)
        require(os.access(args.app / 'Contents/MacOS/assetvault', os.X_OK), 'Mac executable not runnable')
        if args.platform == 'macos-private':
            frameworks = private_frameworks(args.app)
            sources = REVIEW['windows_inventory']()  # Same nine upstream archives, no compiler DLLs.
            sources['libass']['version'] = '0.17.5'
        else:
            sources = REVIEW['inventory'](True)
            formulas = REVIEW['verify_app'](args.app, sources, Path('/opt/homebrew/Cellar'))
            frameworks = json.loads(REVIEW['SOFTWARE'].read_text())
        fixed = {'Contents/' + name for name in ('Info.plist', 'PkgInfo', '_CodeSignature/CodeResources',
                                                 'MacOS/assetvault', 'Resources/AppIcon.icns')}
        prefix = 'AssetVault.app/Contents/Resources/'
        expected = fixed | {'Contents/Resources/' + name for name in shared}
        expected.update('Contents/Frameworks/' + name for name in frameworks)
        expected.add('Contents/Frameworks/libonnxruntime.dylib')
        require(expected == set(actual), 'Unexpected application contents')
        for name, source in shared.items():
            require(digest(actual['Contents/Resources/' + name]) == describe(source)['sha256'],
                    f'Changed Mac resource: {name}')
        files = {'AssetVault.app/' + name: file for name, file in actual.items()}
    else:
        shared['README.md'] = ROOT / 'README.md'
        if args.platform == 'windows':
            sources = REVIEW['windows_inventory']()
            shared.update(windows(args))
        else:
            header = subprocess.check_output(['readelf', '-hd', regular(args.binary)], text=True,
                                             env={**os.environ, 'LC_ALL': 'C'})
            require(os.access(args.binary, os.X_OK) and 'X86-64' in header
                    and '[libmpv.so.2]' in header and '(RPATH)' not in header
                    and '(RUNPATH)' not in header, 'Expected Linux x64 system libmpv build')
            ort = ROOT / 'assets/ort/linux-x64/libonnxruntime.so'
            require(digest(ort) == '4213d6d8c42ac4754865849cb139d31fc39127db6a326babf90bbc81a6eb52fc',
                    'Unexpected Linux ONNX Runtime')
            shared.update({'assetvault': args.binary, 'libonnxruntime.so': ort,
                           'assetvault.png': ROOT / 'assets/icon-256.png', 'AssetVault.desktop': DESKTOP})
            prefix = 'AssetVault-linux-x86_64/'
        files = {prefix + name: source for name, source in shared.items()}
    return files, prefix, sources, formulas


def describe(source):
    if isinstance(source, bytes):
        return dict(bytes=len(source), sha256=hashlib.sha256(source).hexdigest(), mode=0o644)
    return dict(bytes=regular(source).stat().st_size, sha256=digest(source),
                mode=stat.S_IMODE(source.stat().st_mode) & 0o777)


def write_archive(path, files, spec):
    linux = path.name.endswith('.tar.gz')
    writer = tarfile.open(path, 'x:gz', compresslevel=1) if linux else zipfile.ZipFile(path, 'x', zipfile.ZIP_DEFLATED, compresslevel=1)
    with writer:
        for name in sorted(spec):
            source = files[name]
            with (io.BytesIO(source) if isinstance(source, bytes) else regular(source).open('rb')) as stream:
                if linux:
                    info = tarfile.TarInfo(name)
                    info.size, info.mode = spec[name]['bytes'], spec[name]['mode']
                    writer.addfile(info, stream)
                else:
                    info = zipfile.ZipInfo(name)
                    info.external_attr = (stat.S_IFREG | spec[name]['mode']) << 16
                    info.compress_type = zipfile.ZIP_DEFLATED
                    with writer.open(info, 'w', force_zip64=True) as dest:
                        shutil.copyfileobj(stream, dest, 1024 * 1024)


def verify_archive(path, spec):
    pending = spec.copy()
    linux = path.name.endswith('.tar.gz')
    with (tarfile.open(path, 'r|gz') if linux else zipfile.ZipFile(path)) as archive:
        for entry in (archive if linux else archive.infolist()):
            name = entry.name if linux else entry.filename
            expected = pending.pop(name, None)
            require(expected is not None, f'Extra or duplicate member: {name}')
            mode = entry.mode if linux else entry.external_attr >> 16
            require(entry.isreg() if linux else stat.S_ISREG(mode), f'Not regular: {name}')
            size = entry.size if linux else entry.file_size
            require(size == expected['bytes'] and stat.S_IMODE(mode) == expected['mode'],
                    f'Wrong size or permissions: {name}')
            with (archive.extractfile(entry) if linux else archive.open(entry)) as stream:
                actual = hashlib.sha256()
                while block := stream.read(1024 * 1024):
                    actual.update(block)
                require(actual.hexdigest() == expected['sha256'], f'Changed member: {name}')
    require(not pending, f'Missing members: {sorted(pending)}')


def evidence(root, sources, formulas, original, platform):
    cache = root / 'archives'
    cache.mkdir(parents=True)
    for name, entry in sources.items():
        src = REVIEW['archive'](name, entry, original, False)
        shutil.copyfile(src, cache / src.name)
    REVIEW['prepare'](sources, root, False, formulas)
    if platform == 'macos-private':
        policy = json.loads((ROOT / 'docs/multimedia.json').read_bytes())
        for name in ['docs/multimedia.json', 'docs/playback-private.md', 'docs/playback-private.json',
                     'scripts/playback-private-macos.sh', 'scripts/playback-repro.py', 'scripts/test-coretext.c']:
            if name in policy['pins']:
                require(digest(ROOT / name) == policy['pins'][name], f'Changed input: {name}')
            dest = root / 'private' / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, dest)


def fingerprints(root):
    return {name: digest(path) for name, path in tree(root).items()}


def package(args):
    files, prefix, sources, formulas = inputs(args)
    spec = {name: describe(source) for name, source in files.items()}
    for model, pin in MODELS.items():
        require(spec[prefix + model]['sha256'] == pin, f'Unexpected model: {model}')
    omit = {prefix + name for name in MODELS if name.startswith('tags/')}
    report = dict(platform=args.platform, candidate_only=True, full=spec, core_omits=sorted(omit),
                  playback_sources=sorted(sources), system_mpv=args.platform == 'linux')
    out = args.out
    suffix = '.tar.gz' if args.platform == 'linux' else '.zip'
    expected = {'candidate.json', 'full' + suffix, 'core' + suffix}
    if sources:
        expected.add('evidence')
    if args.platform == 'windows':
        expected.add('imports.json')
    if not args.verify:
        out.mkdir(mode=0o700)
        if sources:
            evidence(out / 'evidence', sources, formulas, args.cache, args.platform)
        if args.platform == 'windows':
            shutil.copyfile(args.imports, out / 'imports.json')
    else:
        require(not out.is_symlink() and {p.name for p in out.iterdir()} == expected | {'SHA256SUMS'},
                'Incomplete or unexpected candidate directory')
        if sources:
            # Do not trust the packet's own checksum list as a source of truth.
            with tempfile.TemporaryDirectory() as tmp:
                reference = Path(tmp) / 'evidence'
                evidence(reference, sources, formulas, args.cache, args.platform)
                require(fingerprints(reference) == fingerprints(out / 'evidence'), 'Changed evidence')
        if args.platform == 'windows':
            require(digest(args.imports) == digest(out / 'imports.json'), 'Changed DLL report')
    report_path = out / 'candidate.json'
    for variant in ('full', 'core'):
        path = out / (variant + suffix)
        members = {k: v for k, v in spec.items() if variant == 'full' or k not in omit}
        if not args.verify:
            write_archive(path, files, members)
        verify_archive(regular(path), members)
        print(f'{path.name}: {len(members)} files verified')
    if not args.verify:
        report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + '\n')
    require(json.loads(regular(report_path).read_text()) == report, 'Incorrect candidate report')
    checks = ''.join(f'{digest(path)}  {name}\n' for name, path in sorted(tree(out).items())
                     if name != 'SHA256SUMS')
    if not args.verify:
        require({p.name for p in out.iterdir()} == expected, 'Unexpected candidate output')
        with (out / 'SHA256SUMS').open('x') as marker:
            marker.write(checks)
    require(regular(out / 'SHA256SUMS').read_text() == checks, 'Candidate checksum mismatch')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--verify', action='store_true', help='recheck existing output against original inputs')
    parser.add_argument('--out', required=True, type=Path)
    profiles = parser.add_subparsers(dest='platform', required=True)
    for platform, options in [('linux', ['binary']), ('macos', ['app', 'cache']),
                              ('macos-private', ['app', 'cache']),
                              ('windows', ['binary', 'dlls', 'imports', 'ort', 'cache'])]:
        sub = profiles.add_parser(platform)
        for option in options:
            sub.add_argument('--' + option, required=True, type=Path)
    package(parser.parse_args())
