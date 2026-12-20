#!/usr/bin/env python3
"""Print a locked Rust dependency review inventory, not a licence clearance.

Python 3.11+. Run cargo fetch --locked first. Do not export local manifest
paths, which can contain private usernames and checkout locations.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
TARGETS = (
    'aarch64-apple-darwin',
    'x86_64-pc-windows-gnu',
    'x86_64-unknown-linux-gnu',
)
NOTICE_PREFIXES = ('license', 'licence', 'notice', 'copying', 'copyright', 'unlicense')


def inventory():
    lock = (ROOT / 'Cargo.lock').read_bytes()
    packages = tomllib.loads(lock.decode())['package']
    checksums = {(p['name'], p['version'], p['source']): p['checksum']
                 for p in packages if 'checksum' in p}
    rows = {}
    for target in TARGETS:
        data = json.loads(subprocess.check_output([
            'cargo', 'metadata', '--format-version', '1', '--locked', '--offline',
            '--filter-platform', target,
        ], cwd=ROOT))
        for p in data['packages']:
            if p['id'] in data['workspace_members']:
                continue
            key = p['name'], p['version'], p['source'] or 'local'
            if key not in rows:
                root = Path(p['manifest_path']).parent
                notices = sorted(f.name for f in root.iterdir()
                                 if f.name.lower().startswith(NOTICE_PREFIXES) and f.is_file())
                rows[key] = {
                    'name': key[0], 'version': key[1], 'source': key[2],
                    'checksum': checksums.get(key), 'license': p['license'],
                    'license_file': Path(p['license_file']).name if p['license_file'] else None,
                    'root_notice_candidates': notices, 'targets': [],
                }
            rows[key]['targets'].append(target)
    if lock != (ROOT / 'Cargo.lock').read_bytes():
        raise RuntimeError('Cargo.lock changed during inventory; retry')
    return {
        'lock_sha256': hashlib.sha256(lock).hexdigest(),
        'locked_packages_including_workspace': len(packages),
        'scope': 'Cargo metadata including build and test dependencies, not linked binaries',
        'dependencies': [rows[key] for key in sorted(rows)],
    }


if __name__ == '__main__':
    print(json.dumps(inventory(), indent=2))
