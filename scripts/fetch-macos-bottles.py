#!/usr/bin/env python3
"""Fetch and link exact macOS playback bottles into a dedicated prefix."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import re
import shutil
import tarfile
import tempfile
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
TOOL = runpy.run_path(str(ROOT / 'scripts/verify-macos-playback.py'))
RELOCATE = runpy.run_path(str(ROOT / 'scripts/macho_relocate.py'))


def digest(path):
    return TOOL['digest'](path)


def get_json(url, headers=None):
    request = urllib.request.Request(url, headers=headers or {'User-Agent': 'assetvault-bottle-fetch'})
    with urllib.request.urlopen(request, timeout=90) as response:
        return json.load(response)


def verify_sbom(path, entry):
    document = json.loads(path.read_text())
    packages = document.get('packages', [])
    name = entry['formula']
    source = next((p for p in packages if p.get('name') == name and 'Archive' in p.get('SPDXID', '')), None)
    bottle = next((p for p in packages if p.get('name') == name and 'Bottle' in p.get('SPDXID', '')), None)
    if not source:
        raise ValueError(f'{name}: SBOM source package missing')
    if entry.get('source_download') and source.get('downloadLocation') != entry['source_download']:
        raise ValueError(f'{name}: SBOM source URL mismatch')
    if entry.get('source_sha256') and TOOL['checksum'](source) != entry['source_sha256']:
        raise ValueError(f'{name}: SBOM source hash mismatch')
    if bottle and entry.get('bottle_download') and bottle.get('downloadLocation') != entry['bottle_download']:
        raise ValueError(f'{name}: SBOM bottle URL mismatch')
    if bottle and entry.get('bottle_sha256') and TOOL['checksum'](bottle) != entry['bottle_sha256']:
        raise ValueError(f'{name}: SBOM bottle hash mismatch')
    if bottle and entry.get('license') and bottle.get('licenseConcluded') != entry['license']:
        raise ValueError(f'{name}: SBOM licence mismatch')


def normalized_formula(path):
    text = path.read_text()
    text = re.sub(r'\n  bottle do\n.*?\n  end\n', '\n', text, flags=re.S)
    text = re.sub(r'^\s*(?:deny_network_access!|allow_network_access!(?:\s+:\w+)?)\s*\n', '', text, flags=re.M)
    return re.sub(r'\n{3,}', '\n\n', text).strip()


def link_tree(source, target, force):
    target.mkdir(parents=True, exist_ok=True)
    for child in source.iterdir():
        destination = target / child.name
        if child.is_dir() and not child.is_symlink():
            link_tree(child, destination, force)
            continue
        if destination.exists() or destination.is_symlink():
            if not force:
                raise ValueError(f'Refusing to replace existing path: {destination}')
            if destination.is_dir() and not destination.is_symlink():
                raise ValueError(f'Refusing to replace directory: {destination}')
            destination.unlink()
        destination.symlink_to(child)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lock', type=Path, required=True)
    parser.add_argument('--prefix', type=Path, required=True)
    parser.add_argument('--cache', type=Path, help='optional bottle download cache')
    parser.add_argument('--force', action='store_true', help='allow an existing prefix and replacement symlinks')
    parser.add_argument('--relocate-prefix', type=Path, help='Mach-O install-name prefix (defaults to --prefix)')
    parser.add_argument('--skip-uuid', action='store_true', help='testing only: do not check Mach-O UUIDs')
    args = parser.parse_args()
    lock_path = args.lock if args.lock.is_absolute() else ROOT / args.lock
    lock = json.loads(lock_path.read_text())
    prefix = args.prefix.resolve()
    if prefix == Path('/') or prefix == ROOT:
        raise ValueError('Unsafe prefix')
    if prefix.exists() and any(prefix.iterdir()) and not args.force:
        raise ValueError('Prefix is not empty; use a dedicated prefix or --force')
    prefix.mkdir(parents=True, exist_ok=True)
    if args.cache:
        args.cache.mkdir(parents=True, exist_ok=True)

    for entry in lock['entries']:
        name = entry['formula']
        version = entry['version']
        bottle_url = entry.get('bottle_download')
        bottle_sha = entry.get('bottle_sha256')
        if not bottle_url or not bottle_sha:
            api = get_json(f'https://formulae.brew.sh/api/formula/{urllib.parse.quote(name, safe="")}.json')
            bottle = api['bottle']['stable']['files'][lock.get('platform', 'arm64_sequoia')]
            bottle_url = bottle['url']
            bottle_sha = bottle['sha256']
        image_name = name.replace('@', '/').replace('+', 'x')
        scope = f'repository:homebrew/core/{image_name}:pull'
        token = get_json('https://ghcr.io/token?' + urllib.parse.urlencode({
            'service': 'ghcr.io', 'scope': scope,
        }))['token']
        if args.cache:
            archive = args.cache / f'{name}.tar'
        else:
            archive = Path(tempfile.mkdtemp(prefix='assetvault-bottle-')) / f'{name}.tar'
        if not archive.exists() or digest(archive) != bottle_sha:
            request = urllib.request.Request(bottle_url, headers={'Authorization': f'Bearer {token}'})
            with urllib.request.urlopen(request, timeout=180) as response, archive.open('wb') as output:
                shutil.copyfileobj(response, output)
        if digest(archive) != bottle_sha:
            raise ValueError(f'{name}: bottle digest mismatch')
        with tempfile.TemporaryDirectory(prefix='assetvault-bottle-extract-') as temporary:
            extracted = Path(temporary)
            with tarfile.open(archive) as package:
                package.extractall(extracted, filter='data')
            source = extracted / name / version
            if not source.is_dir():
                raise ValueError(f'{name}: missing bottle root {source}')
            formula = source / '.brew' / f'{name}.rb'
            lock_formula = ROOT / entry['formula_file']
            if digest(lock_formula) != entry['formula_sha256']:
                raise ValueError(f'{name}: lock formula hash mismatch')
            if normalized_formula(formula) != normalized_formula(lock_formula):
                raise ValueError(f'{name}: formula mismatch')
            sbom = source / 'sbom.spdx.json'
            if digest(ROOT / entry['evidence_file']) != entry['evidence_sha256']:
                raise ValueError(f'{name}: lock evidence hash mismatch')
            verify_sbom(sbom, entry)
            for framework in entry['frameworks']:
                bottled = source / 'lib' / framework['file']
                expected_original = framework.get('bottle_file_sha256')
                if not bottled.is_file():
                    raise ValueError(f'{name}: original bottle file missing: {framework["file"]}')
                if expected_original and digest(bottled) != expected_original:
                    raise ValueError(f'{name}: original bottle hash mismatch: {framework["file"]}')
                original = prefix / '.assetvault-bottle-originals' / 'Cellar' / name / version / 'lib' / framework['file']
                original.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(bottled, original)
                if expected_original and digest(original) != expected_original:
                    raise ValueError(f'{name}: original evidence copy mismatch: {framework["file"]}')
            destination = prefix / 'Cellar' / name / version
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copytree(source, destination, dirs_exist_ok=True)
            RELOCATE['relocate_tree'](destination, args.relocate_prefix or prefix)
            for framework in entry['frameworks']:
                installed = destination / 'lib' / framework['file']
                if not installed.is_file():
                    raise ValueError(f'{name}: installed file missing: {framework["file"]}')
                if not args.skip_uuid and TOOL['uuid'](installed) != framework['uuid']:
                    raise ValueError(f'{name}: installed UUID mismatch: {framework["file"]}')
            opt = prefix / 'opt' / name
            opt.parent.mkdir(parents=True, exist_ok=True)
            if opt.exists() or opt.is_symlink():
                if not args.force:
                    raise ValueError(f'Refusing to replace {opt}')
                if opt.is_dir() and not opt.is_symlink():
                    raise ValueError(f'Refusing to replace directory {opt}')
                opt.unlink()
            opt.symlink_to(destination)
            for directory in ('bin', 'lib', 'include', 'share', 'etc', 'sbin', 'Frameworks'):
                if (source / directory).is_dir():
                    link_tree(source / directory, prefix / directory, args.force)
        print(f'Fetched {name} {version}', flush=True)
    print(f'Fetched {len(lock["entries"])} exact formulae into {prefix}')


if __name__ == '__main__':
    main()
