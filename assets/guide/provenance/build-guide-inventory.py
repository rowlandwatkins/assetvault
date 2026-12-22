#!/usr/bin/env python3
"""Pin every reviewed guide JPEG and its provenance category."""
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
GUIDE = HERE.parent


def jpeg_size(data):
    if data[:2] != b'\xff\xd8':
        raise ValueError('not a JPEG')
    offset = 2
    sof = {0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf}
    while offset + 4 <= len(data):
        if data[offset] != 0xff:
            offset += 1
            continue
        marker = data[offset + 1]
        offset += 2
        if marker in {0xd8, 0xd9} or 0xd0 <= marker <= 0xd7:
            continue
        length = int.from_bytes(data[offset:offset + 2], 'big')
        if marker in sof:
            height = int.from_bytes(data[offset + 3:offset + 5], 'big')
            width = int.from_bytes(data[offset + 5:offset + 7], 'big')
            return width, height
        offset += length
    raise ValueError('JPEG dimensions not found')


def origin(name):
    number = int(name[:2])
    if 15 <= number <= 19 or 22 <= number <= 24:
        return 'Fictional loopback catalogue and original media; see capture-manifest.json'
    if number in (20, 21):
        return 'Two MPFB synthetic identities and mirror derivatives; see people-guide-manifest.json'
    if number == 7:
        return 'Original PIL examples; Natural Earth commit ca96624a56bd078437bca8184e78163e5039ad19; earlier GPUI capture'
    if number == 12:
        return 'Original PIL examples and original AssetVault SVG icon; earlier GPUI capture'
    if number == 13:
        return 'In-app guide containing the reviewed guide JPEGs; earlier GPUI capture'
    return 'Original PIL-drawn Examples and synthetic vault; earlier GPUI capture; current JPEG pinned'


def main():
    records = []
    for path in sorted(GUIDE.glob('*.jpg')):
        data = path.read_bytes()
        records.append({
            'file': f'assets/guide/{path.name}',
            'bytes': len(data),
            'sha256': hashlib.sha256(data).hexdigest(),
            'dimensions': list(jpeg_size(data)),
            'origin': origin(path.name),
        })
    inventory = {
        'reviewed_at': '2026-12-22',
        'review_method': 'Full contact-sheet and OCR review plus exact sample-generator recovery. No real people or Civitai metadata identified in the current images.',
        'earlier_capture_limitation': 'Original PNGs for captures 01-14 and 25-26 were not retained. Their current JPEGs are hash-pinned and their original PIL inputs regenerate as recorded in examples-manifest.json.',
        'files': records,
    }
    output = HERE / 'guide-inventory.json'
    output.write_text(json.dumps(inventory, indent=2, sort_keys=True) + '\n')
    print(f'pinned {len(records)} guide images in {output}')


if __name__ == '__main__':
    main()
