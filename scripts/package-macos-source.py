#!/usr/bin/env python3
"""Package deterministic macOS playback sources and exact bottles for restoration."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
PLATFORMS = {
    'golden': ('docs/macos-playback-source-lock.json', 'arm64_golden_gate'),
    'sequoia': ('docs/macos-sequoia-playback-source-lock.json', 'arm64_sequoia'),
}
SCRIPTS = [
    'fetch-macos-bottles.py', 'macho_relocate.py',
    'verify-macos-playback.py', 'package-notices.py', 'playback-bundle.py',
    'package-macos-source.py', 'package-rust-notices.py', 'package-native-notices.py',
    'dependency-inventory.py', 'build-land-data.py', 'test-build-land-data.py',
    'test-guide-provenance.py', 'test-webli-review.py',
    'export-siglip-onnx.py', 'validate-siglip-export.py',
    'setup-siglip-exporter.sh', 'fetch-tag-models.sh', 'make-tag-labels.py',
    'siglip-export-requirements.txt', 'siglip-export-requirements.in',
    'update-manifest.py', 'test-update-manifest.py', 'test-update-migration.py',
    'package-candidate.py', 'test-package-candidate.py', 'playback-review.py',
    'playback-pe.py', 'mingw64.ini', 'sign-macos-app.sh',
]
DOCS = ['licensing.md', 'playback-build.md', 'playback-review.md', 'playback-windows.md',
        'macos-bottles.md', 'macos-playback-source-lock.json',
        'macos-sequoia-playback-source-lock.json', 'windows-toolchain.json',
        'windows-playback-lock.json',
        'dependency-inventory.json', 'rust-notice-inventory.json', 'native-notice-inventory.json',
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
        'playback-software.json', 'playback-macos.json']
README = '''AssetVault macOS playback source candidate
==========================================

This archive contains exact Golden Gate and Sequoia bottle archives, upstream
source archives, formula recipes, SBOM evidence, lock files and restoration
scripts. It is a source candidate, not legal clearance.

Offline bottle restoration (use a new directory for --prefix):

  python3 scripts/fetch-macos-bottles.py \
    --lock docs/macos-sequoia-playback-source-lock.json \
    --prefix /tmp/assetvault-restored --relocate-prefix /opt/homebrew \
    --cache bottles/sequoia --skip-uuid

On macOS, omit --skip-uuid to verify Mach-O UUIDs too. Use
 docs/macos-playback-source-lock.json and bottles/golden for the Golden Gate
set. The fetch script checks bottle blobs, original framework hashes, formula
and SBOM hashes, relocation and installed UUIDs. Original unmodified evidence
copies are preserved under .assetvault-bottle-originals.

For a disposable CI-style build, pour into /opt/homebrew with --force, then:

  bash build-app.sh release
  python3 scripts/verify-macos-playback.py \
    --lock docs/macos-sequoia-playback-source-lock.json \
    --app target/AssetVault.app

Use the Golden Gate lock on the matching local platform. Do not pour into a
real workstation Homebrew without reviewing --force carefully. Original source
archives are included for source review and rebuilding; a complete clean-host
AssetVault/Rust/toolchain rebuild and qualified distribution review remain
release gates. See docs/licensing.md and SHA256SUMS for inventory and limits.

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


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def get_json(url, headers=None):
    request = urllib.request.Request(url, headers=headers or {'User-Agent': 'assetvault-macos-source'})
    with urllib.request.urlopen(request, timeout=90) as response:
        return json.load(response)


def download(url, destination, expected, bearer=None):
    destination.parent.mkdir(parents=True, exist_ok=True)
    headers = {'User-Agent': 'assetvault-macos-source'}
    if bearer:
        headers['Authorization'] = f'Bearer {bearer}'
    request = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(request, timeout=180) as response, destination.open('wb') as output:
        shutil.copyfileobj(response, output)
    if digest(destination) != expected:
        raise ValueError(f'SHA-256 mismatch: {url}')


def bottle_credentials(formula):
    image = formula.replace('@', '/').replace('+', 'x')
    scope = f'repository:homebrew/core/{image}:pull'
    token = get_json('https://ghcr.io/token?' + urllib.parse.urlencode({
        'service': 'ghcr.io', 'scope': scope,
    }))['token']
    return token


def copy(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)


def write_deterministic_tar(root, output):
    with output.open('wb') as raw:
        with gzip.GzipFile(filename='', mode='wb', fileobj=raw, mtime=0) as compressed:
            with tarfile.open(fileobj=compressed, mode='w') as archive:
                for path in sorted(root.rglob('*')):
                    info = archive.gettarinfo(str(path), arcname=str(path.relative_to(root.parent)))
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--version')
    parser.add_argument('--cache', type=Path, default=Path('/tmp/av-macos-source-cache'))
    parser.add_argument('--platforms', choices=['golden', 'sequoia', 'both'], default='both')
    parser.add_argument('--fetch', action='store_true', help='download missing bottles and original sources')
    args = parser.parse_args()
    if args.output.exists() or args.output.is_symlink():
        raise ValueError('Output already exists')
    version = args.version
    if not version:
        with (ROOT / 'Cargo.toml').open('rb') as stream:
            version = tomllib.load(stream)['package']['version']
    selected = ['golden', 'sequoia'] if args.platforms == 'both' else [args.platforms]
    args.cache.mkdir(parents=True, exist_ok=True)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix='.macos-source-', dir=args.output.parent))
    root = staging / f'AssetVault-{version}-macos-playback-source'
    root.mkdir()
    manifest = {'schema': 1, 'status': 'source candidate; qualified review remains', 'platforms': []}
    try:
        for platform in selected:
            lock_relative, bottle_tag = PLATFORMS[platform]
            lock_path = ROOT / lock_relative
            subprocess.run(['python3', str(ROOT / 'scripts/verify-macos-playback.py'), '--lock', lock_relative], cwd=ROOT, check=True)
            lock = json.loads(lock_path.read_text())
            copy(lock_path, root / lock_relative)
            platform_record = {'platform': platform, 'bottle_tag': bottle_tag, 'lock': lock_relative, 'formulae': []}
            for entry in lock['entries']:
                name = entry['formula']
                version = entry['version']
                bottle_url = entry.get('bottle_download')
                bottle_sha = entry.get('bottle_sha256')
                if not bottle_url or not bottle_sha:
                    api = get_json(f'https://formulae.brew.sh/api/formula/{urllib.parse.quote(name, safe="")}.json')
                    bottle = api['bottle']['stable']['files'][bottle_tag]
                    bottle_url = bottle['url']
                    bottle_sha = bottle['sha256']
                bottle_cache = args.cache / 'bottles' / platform / f'{name}.tar'
                if not bottle_cache.exists() or digest(bottle_cache) != bottle_sha:
                    if not args.fetch:
                        raise ValueError(f'Missing bottle {bottle_cache}; use --fetch')
                    download(bottle_url, bottle_cache, bottle_sha, bottle_credentials(name))
                if digest(bottle_cache) != bottle_sha:
                    raise ValueError(f'Bottle mismatch: {name}')
                bottle_target = root / 'bottles' / platform / f'{name}.tar'
                copy(bottle_cache, bottle_target)

                source_url = entry.get('source_download')
                source_sha = entry.get('source_sha256')
                revision = entry.get('source_revision')
                source_record = {'url': source_url, 'sha256': source_sha, 'revision': revision}
                if revision:
                    source_cache = args.cache / 'sources' / platform / f'{name}-{version}.tar.gz'
                    if not source_cache.exists():
                        if not args.fetch:
                            raise ValueError(f'Missing Git source {name}; use --fetch')
                        with tempfile.TemporaryDirectory(prefix='assetvault-git-source-') as temporary:
                            checkout = Path(temporary) / name
                            subprocess.run(['git', 'clone', '--filter=tree:0', '--quiet', source_url, str(checkout)], check=True)
                            actual = subprocess.check_output(['git', '-C', str(checkout), 'rev-parse', revision], text=True).strip()
                            if actual != revision:
                                raise ValueError(f'{name}: Git revision mismatch: {actual}')
                            source_cache.parent.mkdir(parents=True, exist_ok=True)
                            archived = subprocess.check_output(['git', '-C', str(checkout), 'archive', '--format=tar',
                                                                f'--prefix={name}-{version}/', revision])
                            source_cache.write_bytes(gzip.compress(archived, mtime=0))
                    source_sha = digest(source_cache)
                    source_record['sha256'] = source_sha
                else:
                    if not source_url or not source_sha:
                        raise ValueError(f'{name}: missing original source URL/hash')
                    filename = source_url.rsplit('/', 1)[-1]
                    source_cache = args.cache / 'sources' / platform / filename
                    if not source_cache.exists() or digest(source_cache) != source_sha:
                        if not args.fetch:
                            raise ValueError(f'Missing source {source_cache}; use --fetch')
                        download(source_url, source_cache, source_sha)
                    if digest(source_cache) != source_sha:
                        raise ValueError(f'Source mismatch: {name}')
                source_target = root / 'sources' / platform / source_cache.name
                copy(source_cache, source_target)
                source_record['archive'] = str(source_target.relative_to(root))
                source_record['archive_sha256'] = digest(source_target)

                for key in ('formula_file', 'evidence_file'):
                    relative = entry[key]
                    copy(ROOT / relative, root / relative)
                platform_record['formulae'].append({
                    'formula': name,
                    'version': version,
                    'bottle': {'url': bottle_url, 'sha256': bottle_sha,
                               'archive': str(bottle_target.relative_to(root)),
                               'archive_sha256': digest(bottle_target)},
                    'source': source_record,
                    'formula_file': entry['formula_file'],
                    'evidence_file': entry['evidence_file'],
                })
                print(f'{platform}: {name} {version}', flush=True)
            manifest['platforms'].append(platform_record)

        for name in SCRIPTS:
            copy(ROOT / 'scripts' / name, root / 'scripts' / name)
        copy(ROOT / 'build-app.sh', root / 'build-app.sh')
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
        (root / 'source-manifest.json').write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
        sums = []
        for path in sorted(root.rglob('*')):
            if path.is_file() and path.name != 'SHA256SUMS':
                sums.append(f'{digest(path)}  {path.relative_to(root)}')
        (root / 'SHA256SUMS').write_text('\n'.join(sums) + '\n')
        write_deterministic_tar(root, args.output)
        checksum = digest(args.output)
        args.output.with_suffix(args.output.suffix + '.sha256').write_text(f'{checksum}  {args.output.name}\n')
        print(f'{args.output}\nSHA-256: {checksum}\nBytes: {args.output.stat().st_size}')
    finally:
        shutil.rmtree(staging)


if __name__ == '__main__':
    main()
