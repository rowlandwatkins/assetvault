#!/usr/bin/env python3
"""Hash the 20 original guide examples or verify a regenerated directory."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile

HERE = Path(__file__).resolve().parent
EXAMPLES = HERE / 'examples'
GENERATOR_SHA256 = 'b7ef02adb7b2bc0d3a72385495eff3de4908dc4e05e97d8e913d3ea18ce7a085'
CAMERA_UPDATE_SHA256 = 'b87d04f15df353c303cb116ed010aa9692db84b49d16c491472c564bfa729bd7'


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def zip_entries(path):
    with zipfile.ZipFile(path) as archive:
        return {name: hashlib.sha256(archive.read(name)).hexdigest() for name in archive.namelist()}


def manifest():
    files = []
    for path in sorted(EXAMPLES.iterdir()):
        if not path.is_file():
            continue
        if path.name == '11-heic-photo.heic' or path.name == '12-modern-avif.avif':
            origin = 'macOS 27.2.1 sips conversion of 20-hero.png'
            regeneration = 'byte-identical'
        elif path.name == '06-camera-exif.jpg':
            origin = 'generate-examples.py plus update-camera-exif.py'
            regeneration = 'byte-identical'
        elif path.name == '19-pyramid.3mf':
            origin = 'generate-examples.py'
            regeneration = 'zip-entries-identical-timestamps-vary'
        else:
            origin = 'generate-examples.py'
            regeneration = 'byte-identical'
        record = {
            'file': path.name,
            'bytes': path.stat().st_size,
            'sha256': sha256(path),
            'origin': origin,
            'regeneration': regeneration,
        }
        if path.name == '19-pyramid.3mf':
            record['entries'] = zip_entries(path)
        files.append(record)
    return {
        'generator': 'generate-examples.py',
        'generator_sha256': GENERATOR_SHA256,
        'camera_update': 'update-camera-exif.py',
        'camera_update_sha256': CAMERA_UPDATE_SHA256,
        'source_session': {
            'id': '01a27681-a8f3-731f-bb82-97723ff8fa2d',
            'generator_line': 6493,
            'generator_command_sha256': 'ebfe67d38b63770abc0eab21b01a559365463c8a2fda836ac79474be51e9be86',
            'camera_update_line': 7287,
            'camera_update_command_sha256': 'fdeb6fe034bcfc7b68952592048adb4bd043cb399cd38bea78c4a6db2ce41976',
        },
        'font': 'Aileron Regular 1.102; see license-evidence/Aileron-Provenance.txt',
        'sips': {
            'platform': 'macOS 27.2.1 (26B131)',
            'source': '20-hero.png',
            'heic_sha256': 'ea802b3d061a86602718fd5be2db4a68930f2447c3c7e903d1065e2f9ba76c05',
            'avif_sha256': 'be61cdba0a2509db8c070214cf9d05717026d1e2d1827d2d2ac6bbc99908348a',
            'byte_identical': True,
        },
        'summary': '19 files regenerate byte-identically; 19-pyramid.3mf has identical uncompressed entries and only ZIP timestamps vary.',
        'files': files,
    }


def check_rebuild(directory):
    expected = manifest()['files']
    failures = []
    for record in expected:
        candidate = directory / record['file']
        if not candidate.is_file():
            failures.append(f"missing {record['file']}")
            continue
        if record['file'] == '19-pyramid.3mf':
            if zip_entries(candidate) != record['entries']:
                failures.append('3MF entries differ')
        elif sha256(candidate) != record['sha256']:
            failures.append(f"hash differs: {record['file']}")
    if failures:
        raise SystemExit('\n'.join(failures))
    print(f'Verified all {len(expected)} regenerated examples (3MF compared by entries).')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check-rebuild', type=Path)
    args = parser.parse_args()
    if args.check_rebuild:
        check_rebuild(args.check_rebuild)
        return
    output = HERE / 'examples-manifest.json'
    output.write_text(json.dumps(manifest(), indent=2, sort_keys=True) + '\n')
    print(f'wrote {output}')


if __name__ == '__main__':
    main()
