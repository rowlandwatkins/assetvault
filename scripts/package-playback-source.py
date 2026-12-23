#!/usr/bin/env python3
"""Build a deterministic source-candidate archive for pinned Windows playback."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import tarfile
import tempfile
import tomllib
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = [
    'build-playback.sh', 'playback-mingw.sh', 'mingw64.ini', 'playback-pe.py',
    'playback-repro.py', 'playback-tools-requirements.txt', 'package-playback-source.py',
    'package-notices.py', 'package-rust-notices.py', 'package-native-notices.py', 'dependency-inventory.py',
    'build-land-data.py', 'test-build-land-data.py', 'test-guide-provenance.py', 'test-webli-review.py',
    'export-siglip-onnx.py', 'validate-siglip-export.py', 'setup-siglip-exporter.sh',
    'fetch-tag-models.sh', 'make-tag-labels.py', 'siglip-export-requirements.txt',
    'siglip-export-requirements.in', 'update-manifest.py',
    'test-update-manifest.py', 'test-update-migration.py',
    'package-candidate.py', 'test-package-candidate.py', 'playback-review.py',
]
DOCS = [
    'playback-macos.json', 'playback-build.md', 'playback-review.md', 'playback-windows.md',
    'macos-playback-source-lock.json', 'macos-sequoia-playback-source-lock.json', 'windows-toolchain.json',
    'windows-toolchain.md', 'windows-playback-build.json', 'windows-playback-lock.json',
    'licensing.md', 'dependency-inventory.json', 'rust-notice-inventory.json', 'native-notice-inventory.json',
    'macos-notice-inventory.json', 'windows-notice-inventory.json',
    'distribution-review-2026-12-22.md', 'distribution-review-2026-12-23.md', 'semantic-tags.md',
    'natural-earth/provenance.json', 'natural-earth/ne_110m_land.geojson',
    'natural-earth/terms-of-use.html',
    'siglip-onnx/README.md', 'siglip-onnx/review-2026-12-22.md',
    'siglip-onnx/review-2026-12-23.md', 'siglip-onnx/wd-README.md',
    'siglip-onnx/big-vision-source-notices.txt',
    'siglip-onnx/webli-qualified-review-packet-2026-12-23.md',
    'siglip-onnx/webli-review-sources/manifest.json',
    'siglip-onnx/webli-review-sources/us-17-usc-107.html',
    'siglip-onnx/webli-review-sources/us-copyright-office-fair-use.html',
    'siglip-onnx/webli-review-sources/eu-2019-790-article-3.html',
    'siglip-onnx/webli-review-sources/eu-2019-790-article-4.html',
    'siglip-onnx/webli-review-sources/uk-cdpa-29a.html',
    'siglip-onnx/webli-review-sources/japan-copyright-act.xml',
    'siglip-onnx/webli-review-sources/japan-copyright-act-html.zip',
    'siglip-onnx/webli-review-sources/japan-copyright-act.html',
    'siglip-onnx/webli-review-sources/japan-law-metadata.json',
    'siglip-onnx/webli-review-sources/pali-webli-paper.html',
    'siglip-onnx/webli-review-sources/siglip2-paper.html',
    'siglip-onnx/webli-review-sources/siglip2-abs.html',
    'siglip-onnx/webli-review-sources/clip-the-bias.html',
    'siglip-onnx/webli-review-sources/clip-the-bias-abs.html',
    'siglip-onnx/webli-review-sources/no-filter.html',
    'siglip-onnx/webli-review-sources/no-filter-abs.html',
    'siglip-onnx/webli-evidence-extract.json',
    'siglip-onnx/webli-external-review-request-2026-12-23.md',
    'siglip-onnx/source-pins.json', 'siglip-onnx/jaxcv-repo.json',
    'siglip-onnx/jaxcv-tree.json', 'siglip-onnx/danbooru-terms-commit.json',
    'siglip-onnx/danbooru-license-commit.json',
    'siglip-onnx/big-vision-license-commit.json',
    'siglip-onnx/export-manifest.json',
    'siglip-onnx/validation.json', 'siglip-onnx/validation-macos.json',
    'siglip-onnx/validation-linux.log', 'siglip-onnx/validation-macos.log',
    'siglip-onnx/reproducibility.json',
    'siglip-onnx/canonical-README.md', 'siglip-onnx/canonical-config.json',
    'siglip-onnx/webli-paper.html', 'siglip-onnx/danbooru-terms.erb',
    'siglip-onnx/danbooru-LICENSE', 'siglip-onnx/big-vision-LICENSE',
    'siglip-onnx/google-model-api.json', 'siglip-onnx/wd-model-api.json',
    'siglip-onnx/onnx-community-model-api.json',
    'siglip-onnx/previous-conversion-comparison.log', 'siglip-onnx/rust-inference.log',
    'siglip-onnx/canonical-validation.log',
    'update-migration.md', 'update-release-note.md', 'updates.md',
    'user-guide.md', 'ci.md', 'multimedia.json', 'playback-private.json',
    'playback-software.json',
]
NOTICE_README = '''
Notice regeneration (after cargo fetch --locked and with the recorded caches):
  python3 scripts/dependency-inventory.py > docs/dependency-inventory.json
  python3 scripts/package-rust-notices.py docs/dependency-inventory.json --fetch
  python3 scripts/package-native-notices.py
  python3 scripts/package-notices.py <staging-directory>
  python3 scripts/test-guide-provenance.py
  python3 scripts/test-webli-review.py
  python3 scripts/test-build-land-data.py
  python3 scripts/fetch-tag-models.sh --with-builder
The native script accepts --mac-cache, --windows-sources and --toolchain-cache
for the exact archives included here. Notice inventories are evidence, not
legal clearance; review gaps remain documented in the reports.
'''
README = '''AssetVault Windows playback source candidate
============================================

This archive contains the pinned playback sources, build recipes, exact DLL
report, toolchain recipes and available GCC/MinGW-w64 source archives. It is a
source candidate, not legal clearance or a claim that every host/generated
input has been resolved.

Rebuild on a provisioned Python 3.14 x86-64 Linux host with the exact container
and native packages recorded in docs/windows-playback-build.json:

  python3 -m venv /tmp/assetvault-playback-tools
  /tmp/assetvault-playback-tools/bin/pip install --require-hashes \
    -r scripts/playback-tools-requirements.txt
  export PATH=/tmp/assetvault-playback-tools/bin:$PATH
  bash scripts/build-playback.sh /tmp/assetvault-player --windows --offline sources
  python3 scripts/playback-pe.py /tmp/assetvault-player/runtime/bin \
    /tmp/assetvault-dlls --toolchain /usr/x86_64-w64-mingw32/bin \
    > /tmp/assetvault-report.json
  cmp /tmp/assetvault-report.json docs/windows-playback-lock.json

Use a new output directory for each build. The offline build checks every
source archive hash and disables Meson downloads. Compiler binaries, Windows
SDK/CRT headers, selected generated Unicode inputs and other host provisions
still require the review recorded in docs/windows-toolchain.md. GCC Runtime
Library Exception, winpthreads, FreeType, HarfBuzz, Vulkan header and all other
notice/source obligations remain subject to qualified distribution review.
'''
README += NOTICE_README


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def copy(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)


def fetch(url, destination, expected):
    if not url.startswith('https://'):
        raise ValueError(f'Non-HTTPS source: {url}')
    destination.parent.mkdir(parents=True, exist_ok=True)
    request = urllib.request.Request(url, headers={'User-Agent': 'assetvault-source-packager'})
    with urllib.request.urlopen(request, timeout=120) as response, destination.open('wb') as output:
        shutil.copyfileobj(response, output)
    if digest(destination) != expected:
        raise ValueError(f'SHA-256 mismatch: {url}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('artifact', type=Path, help='windows-playback artifact directory')
    parser.add_argument('output', type=Path, help='new .tar.gz output path')
    parser.add_argument('--version', help='release version (defaults to Cargo.toml)')
    parser.add_argument('--toolchain-cache', type=Path, help='optional GCC/MinGW source and recipe cache')
    parser.add_argument('--fetch', action='store_true', help='download missing toolchain sources/recipes')
    args = parser.parse_args()
    artifact = args.artifact.resolve(strict=True)
    if not artifact.is_dir() or artifact.is_symlink():
        raise ValueError('Artifact must be a real directory')
    if args.output.exists() or args.output.is_symlink():
        raise ValueError('Output already exists')
    version = args.version
    if not version:
        with (ROOT / 'Cargo.toml').open('rb') as stream:
            version = tomllib.load(stream)['package']['version']

    lock = json.loads((ROOT / 'docs/windows-playback-lock.json').read_text())
    report = json.loads((artifact / 'evidence/report.json').read_text())
    if report != lock:
        raise ValueError('Artifact report differs from the reviewed lock')
    build = json.loads((ROOT / 'docs/windows-playback-build.json').read_text())
    for name, record in lock.items():
        path = artifact / 'dlls' / name
        if not path.is_file() or path.stat().st_size != record['bytes'] or digest(path) != record['sha256']:
            raise ValueError(f'DLL mismatch: {name}')
    if not (artifact / 'runtime/lib/libmpv.dll.a').is_file():
        raise ValueError('Missing libmpv import library')
    for name, expected in build['source_archives'].items():
        path = artifact / 'sources' / name
        if not path.is_file() or digest(path) != expected:
            raise ValueError(f'Playback source mismatch: {name}')

    args.output.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix='.playback-source-', dir=args.output.parent))
    root = staging / f'AssetVault-{version}-windows-playback-source'
    root.mkdir()
    try:
        shutil.copytree(artifact / 'sources', root / 'sources')
        (root / 'evidence').mkdir()
        for name in ('report.json', 'tool-versions.txt', 'vulkan-headers.json'):
            copy(artifact / 'evidence' / name, root / 'evidence' / name)
        for name in SCRIPTS:
            copy(ROOT / 'scripts' / name, root / 'scripts' / name)
        for name in DOCS:
            copy(ROOT / 'docs' / name, root / 'docs' / name)
        copy(ROOT / 'LICENSE', root / 'LICENSE')
        copy(ROOT / '.gitattributes', root / '.gitattributes')
        copy(ROOT / 'SOURCE-OFFER.md', root / 'SOURCE-OFFER.md')
        for directory in ('notices', 'faces/licenses', 'tags/licenses'):
            shutil.copytree(ROOT / 'assets' / directory, root / 'assets' / directory)
        copy(ROOT / 'src/media/land.txt', root / 'src/media/land.txt')
        copy(ROOT / 'src/update/windows-playback.txt', root / 'src/update/windows-playback.txt')
        shutil.copytree(ROOT / 'assets/guide', root / 'assets/guide')
        for name in ('README.md', 'labels.bin', 'labels.txt', 'danbooru_tags.csv'):
            copy(ROOT / 'assets/tags' / name, root / 'assets/tags' / name)
        for name in ('latest.json', 'latest.json.sig'):
            copy(ROOT / 'tests/fixtures/v0.5.2' / name, root / 'tests/fixtures/v0.5.2' / name)
        (root / 'README-SOURCE.txt').write_text(README)

        toolchain = json.loads((ROOT / 'docs/windows-toolchain.json').read_text())
        copy(ROOT / 'docs/windows-toolchain.json', root / 'toolchain/windows-toolchain.json')
        for name, record in toolchain['sources'].items():
            filename = record['url'].rsplit('/', 1)[-1]
            cached = args.toolchain_cache / filename if args.toolchain_cache else None
            if cached and cached.is_file():
                copy(cached, root / 'toolchain/sources' / filename)
            elif args.fetch:
                fetch(record['url'], root / 'toolchain/sources' / filename, record['sha256'])
            else:
                raise ValueError(f'Missing toolchain source {filename}; use --toolchain-cache or --fetch')
            if digest(root / 'toolchain/sources' / filename) != record['sha256']:
                raise ValueError(f'Toolchain source mismatch: {filename}')
        for name, record in toolchain['packages'].items():
            filename = f'{name}.PKGBUILD'
            cached = args.toolchain_cache / filename if args.toolchain_cache else None
            destination = root / 'toolchain/recipes' / filename
            if cached and cached.is_file():
                copy(cached, destination)
            elif args.fetch:
                fetch(record['recipe'], destination, record['recipe_sha256'])
            else:
                raise ValueError(f'Missing recipe {filename}; use --toolchain-cache or --fetch')
            if digest(destination) != record['recipe_sha256']:
                raise ValueError(f'Recipe mismatch: {filename}')

        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open('wb') as raw:
            with gzip.GzipFile(filename='', mode='wb', fileobj=raw, mtime=0) as compressed:
                with tarfile.open(fileobj=compressed, mode='w') as archive:
                    for path in sorted(root.rglob('*')):
                        info = archive.gettarinfo(str(path), arcname=str(path.relative_to(staging)))
                        info.uid = info.gid = 0
                        info.uname = info.gname = ''
                        info.mtime = 0
                        if path.is_file():
                            info.mode = 0o755 if path.suffix in ('.sh', '.py') else 0o644
                            with path.open('rb') as stream:
                                archive.addfile(info, stream)
                        else:
                            info.mode = 0o755
                            archive.addfile(info)
        checksum = digest(args.output)
        args.output.with_suffix(args.output.suffix + '.sha256').write_text(
            f'{checksum}  {args.output.name}\n'
        )
        print(f'{args.output}\nSHA-256: {checksum}\nBytes: {args.output.stat().st_size}')
    finally:
        shutil.rmtree(staging)


if __name__ == '__main__':
    main()
