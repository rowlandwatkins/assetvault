#!/usr/bin/env python3
"""Verify macOS playback evidence and optionally the exact application bundle."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parent.parent
LOCK = ROOT / 'docs/macos-playback-source-lock.json'


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def checksum(package):
    return next((item['checksumValue'] for item in package.get('checksums', [])
                 if item.get('algorithm') == 'SHA256'), None)


def uuid(path):
    result = subprocess.run(['otool', '-l', str(path)], check=True, text=True, capture_output=True).stdout
    match = re.search(r'\buuid ([0-9A-F-]{36})', result)
    if not match:
        raise ValueError(f'Missing Mach-O UUID: {path}')
    return match.group(1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app', type=Path, help='AssetVault.app to compare with the lock')
    parser.add_argument('--lock', type=Path, default=LOCK, help='platform source-lock JSON')
    parser.add_argument('--source-prefix', type=Path, help='override the lock prefix for a local build')
    args = parser.parse_args()
    lock_path = args.lock if args.lock.is_absolute() else ROOT / args.lock
    lock = json.loads(lock_path.read_text())
    entries = lock['entries']
    assert len(entries) == lock['formula_count'] == 42
    assert sum(len(entry['frameworks']) for entry in entries) == lock['framework_count'] == 50
    sboms = 0
    receipts = 0
    for entry in entries:
        name = entry['formula']
        assert entry['formula_match_verified'] is True, name
        formula = ROOT / entry['formula_file']
        assert formula.is_file() and digest(formula) == entry['formula_sha256'], name
        evidence = ROOT / entry['evidence_file']
        assert evidence.is_file() and digest(evidence) == entry['evidence_sha256'], name
        formula_text = formula.read_text()
        if entry.get('source_sha256'):
            assert entry['source_sha256'] in formula_text, f'{name}: source hash absent from recipe'
        if entry.get('source_revision'):
            assert entry['source_revision'] in formula_text, f'{name}: Git revision absent from recipe'
        if evidence.name.endswith('.spdx.json'):
            sboms += 1
            document = json.loads(evidence.read_text())
            packages = document.get('packages', [])
            bottle = next((p for p in packages if p.get('name') == name and 'Bottle' in p.get('SPDXID', '')), None)
            source = next((p for p in packages if p.get('name') == name and 'Archive' in p.get('SPDXID', '')), None)
            assert source, name
            assert source.get('downloadLocation') == entry.get('source_download'), name
            if bottle:
                assert bottle.get('downloadLocation') == entry.get('bottle_download'), name
                assert bottle.get('licenseConcluded') == entry.get('license'), name
                if entry.get('bottle_sha256'):
                    assert checksum(bottle) == entry['bottle_sha256'], name
            else:
                assert entry.get('bottle_download') and entry.get('bottle_sha256'), name
            if entry.get('source_sha256'):
                assert checksum(source) == entry['source_sha256'], name
        else:
            receipts += 1
            receipt = json.loads(evidence.read_text())
            assert receipt['source']['tap_git_head'] == entry['formula_commit'], name
            assert receipt['source']['path'].endswith(entry['formula_path']), name
            assert entry['source_download'] in formula_text and entry['source_sha256'] in formula_text, name
    assert sboms == lock.get('sbom_count', 41)
    assert receipts == lock.get('receipt_count', 1)

    if args.app:
        frameworks = args.app / 'Contents/Frameworks'
        expected = {framework['file']: (entry, framework)
                    for entry in entries for framework in entry['frameworks']}
        expected['libonnxruntime.dylib'] = (None, lock['onnxruntime'])
        actual = {path.name: path for path in frameworks.glob('*.dylib')}
        missing = set(expected) - set(actual)
        assert not missing, f'Missing locked frameworks: {sorted(missing)}'
        by_uuid = {record['uuid']: (name, record) for name, (_, record) in expected.items()}
        assert len(by_uuid) == len(expected), 'Duplicate framework UUID in lock'
        aliases = 0
        for name, path in actual.items():
            actual_uuid = uuid(path)
            if name not in expected:
                assert actual_uuid in by_uuid, f'{name}: alias has no locked UUID'
                if path.is_symlink():
                    target = path.resolve()
                    assert target.parent == frameworks.resolve() and target.name in expected, \
                        f'{name}: alias target is outside the locked framework set'
                aliases += 1
                continue
            _, record = expected[name]
            assert actual_uuid == record['uuid'], f'{name}: UUID differs'
            source = Path(record['source_path'])
            if args.source_prefix and lock.get('prefix'):
                source = Path(str(source).replace(lock['prefix'], str(args.source_prefix), 1))
            if not source.is_absolute():
                source = ROOT / source
            expected_hash = (record.get('bottle_file_sha256') or record.get('cellar_sha256')
                             or record.get('source_sha256'))
            assert source.is_file(), f'{name}: original source library is unavailable: {source}'
            assert digest(source) == expected_hash, f'{name}: original source SHA-256 differs'
        print(f'Accepted {aliases} soname aliases mapped to locked UUIDs')
    print(f'Verified {len(entries)} formulae, 50 playback dylibs, {sboms} SBOMs and {receipts} install receipt')
    if args.app:
        print(f'Verified application UUIDs and original source hashes (not bundler-dependent bytes): {args.app}')


if __name__ == '__main__':
    main()
