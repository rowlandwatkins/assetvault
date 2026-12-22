"""Build or independently recheck the unsigned bytes before the signing step."""

import argparse
import hashlib
import json
from pathlib import Path
import re

# Installer compatibility is independent of the filenames and DLL layout.
ARCHIVES = {
    'macos-arm64-v2': 'macOS-arm64.zip',
    'windows-x86_64-v2': 'windows-x86_64.zip',
    'linux-x86_64-v2': 'linux-x86_64.tar.gz',
}
MODELS = {
    'vision_model_fp16.onnx': 'bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3',
    'wd-vit-tagger-v3.onnx': '35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6',
}


def regular(path):
    if path.is_symlink() or not path.is_file() or not path.stat().st_size:
        raise ValueError(f'Missing, empty or redirected release file: {path.name}')


def build(dist, version):
    if not re.fullmatch(r'(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}', version):
        raise ValueError('Expected a numeric major.minor.patch release')
    if tuple(map(int, version.split('.'))) <= (0, 5, 2):
        raise ValueError('Do not replace a pre-migration release')
    platforms = {}
    for key, suffix in ARCHIVES.items():
        entry = {}
        for variant, prefix in [('core', 'core-'), ('full', '')]:
            path = dist / f'AssetVault-{version}-{prefix}{suffix}'
            regular(path)
            with path.open('rb') as stream:
                digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            entry[f'{variant}_file'] = path.name
            entry[f'{variant}_sha256'] = digest
            entry[f'{variant}_size'] = path.stat().st_size
        platforms[key] = entry
    return {'version': version, 'platforms': platforms, 'tag_models': [
        {'file': name, 'sha256': digest} for name, digest in MODELS.items()
    ]}


def encode(manifest):
    return json.dumps(manifest, separators=(',', ':')).encode('utf-8')


def verify(dist, version):
    path = dist / 'latest.json'
    regular(path)
    data = path.read_bytes()
    # Keep this allowlist independent of the generator: never sign a legacy alias.
    if set(json.loads(data)['platforms']) != {
        'macos-arm64-v2', 'windows-x86_64-v2', 'linux-x86_64-v2'
    }:
        raise ValueError('Unexpected installer routes: only the three v2 keys are permitted')
    # Exact comparison also rejects duplicate JSON keys and changed serialization.
    if data != encode(build(dist, version)):
        raise ValueError('Manifest bytes do not match the six release archives and model pins')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('dist', type=Path)
    parser.add_argument('version')
    parser.add_argument('--verify', action='store_true')
    args = parser.parse_args()
    if args.verify:
        verify(args.dist, args.version)
    else:
        data = encode(build(args.dist, args.version))
        with (args.dist / 'latest.json').open('xb') as output:
            output.write(data)
