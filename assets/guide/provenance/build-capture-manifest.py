#!/usr/bin/env python3
"""Convert final 2400x1600 GPUI captures to guide JPEGs and hash manifests."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image

MAPPING = {
    '15-ai-models.jpg': '15-ai-models.png',
    '16-ai-filters.jpg': '16-ai-filters.png',
    '17-ai-details.jpg': '17-ai-details.png',
    '18-ai-settings.jpg': '18-ai-settings.png',
    '19-ai-downloads.jpg': '19-ai-downloads.png',
    '20-people.jpg': '20-people-final.png',
    '21-people-overlay.jpg': '21-people-overlay.png',
    '22-ai-image-tags.jpg': '22-ai-image-tags.png',
    '23-ai-tag-viewer.jpg': '23-ai-tag-viewer.png',
    '24-ai-user-viewer.jpg': '24-ai-user-viewer.png',
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--png-dir', type=Path, default=Path('/tmp'))
    parser.add_argument('--repo', type=Path, default=Path(__file__).resolve().parents[3])
    args = parser.parse_args()
    records = []
    for destination, source in MAPPING.items():
        png = args.png_dir / source
        output = args.repo / 'assets/guide' / destination
        image = Image.open(png).convert('RGB')
        if image.size != (2400, 1600):
            raise ValueError(f'{png}: expected 2400x1600, got {image.size}')
        image = image.resize((900, 600), Image.Resampling.LANCZOS)
        image.save(output, 'JPEG', quality=90, optimize=True)
        records.append({
            'file': f'assets/guide/{destination}',
            'capture_png': source,
            'capture_png_sha256': hashlib.sha256(png.read_bytes()).hexdigest(),
            'jpeg_sha256': hashlib.sha256(output.read_bytes()).hexdigest(),
            'jpeg_bytes': output.stat().st_size,
            'dimensions': [900, 600],
        })
    manifest = {
        'captures': records,
        'source_inputs': 'source-inputs.json',
        'notes': [
            'AI Browser captures use only the fictional loopback catalogue and original media in this directory.',
            'People captures use only person-3 and person-7 plus their documented horizontal-mirror derivatives.',
            'No real Civitai artwork, usernames, metadata, or face photographs are intentionally included.',
        ],
    }
    output = Path(__file__).resolve().parent / 'capture-manifest.json'
    output.write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
    print(f'wrote {len(records)} guide JPEGs and {output}')


if __name__ == '__main__':
    main()
