#!/usr/bin/env python3
"""Build the two-identity People guide set from the original MPFB renders."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image, ImageOps


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, default=Path('/tmp/av-mpfb/people'))
    parser.add_argument('--output', type=Path, default=Path('/tmp/av-mpfb/people-guide'))
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    records = []
    for index in (3, 7):
        base = args.source / f'person-{index}.png'
        alt = args.source / f'person-{index}-alt.png'
        data = base.read_bytes()
        (args.output / base.name).write_bytes(data)
        ImageOps.mirror(Image.open(base).convert('RGB')).save(args.output / alt.name, optimize=True)
        records.append({
            'identity': f'synthetic-person-{index}',
            'original': base.name,
            'original_sha256': hashlib.sha256(data).hexdigest(),
            'derivative': alt.name,
            'derivative_sha256': hashlib.sha256((args.output / alt.name).read_bytes()).hexdigest(),
            'operation': 'horizontal mirror',
        })
    manifest = {
        'license': 'CC0 1.0 Universal bundled assets; MakeHuman excludes renders/exports from its claims; MPFB2 source GPL-3.0-or-later',
        'source_render_manifest': str(args.source / 'manifest.json'),
        'selection_note': 'Two synthetic identities selected for the People guide; the full eight-identity scan grouped seven together, so those results are not presented as accurate grouping.',
        'identities': records,
    }
    (args.output / 'manifest.json').write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')


if __name__ == '__main__':
    main()
