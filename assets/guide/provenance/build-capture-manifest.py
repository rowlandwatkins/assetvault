#!/usr/bin/env python3
"""Convert final GPUI captures to 900x600 guide JPEGs and hash manifests."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image

MAPPING = {
    '01-overview.jpg': '01-overview.png',
    '02-sort.jpg': '02-sort.png',
    '03-search.jpg': '03-search.png',
    '04-viewer.jpg': '04-viewer.png',
    '05-3d-viewer.jpg': '05-3d-viewer.png',
    '06-exif.jpg': '06-exif.png',
    '07-map-overlay.jpg': '07-map-overlay.png',
    '08-new-menu.jpg': '08-new-menu.png',
    '09-vault-unlock.jpg': '09-vault-unlock.png',
    '10-vault-grid.jpg': '10-vault-grid.png',
    '11-vault-viewer.jpg': '11-vault-viewer.png',
    '12-about.jpg': '12-about.png',
    '13-user-guide.jpg': '13-user-guide.png',
    '14-dark-mode.jpg': '14-dark-mode.png',
    '15-ai-models.jpg': '15-ai-models.png',
    '16-ai-filters.jpg': '16-ai-filters.png',
    '17-ai-details.jpg': '17-ai-details.png',
    '18-ai-settings.jpg': '18-ai-settings.png',
    '19-ai-downloads.jpg': '19-ai-downloads.png',
    '20-people.jpg': '20-people.png',
    '21-people-overlay.jpg': '21-people-overlay.png',
    '22-ai-image-tags.jpg': '22-ai-image-tags.png',
    '23-ai-tag-viewer.jpg': '23-ai-tag-viewer.png',
    '24-ai-user-viewer.jpg': '24-ai-user-viewer.png',
    '25-activity-local-tasks.jpg': '25-activity-local-tasks.png',
    '26-settings-updates.jpg': '26-settings-updates.png',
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
        image = Image.open(png)
        capture_dimensions = list(image.size)
        if image.size not in ((2400, 1600), (2400, 1602)):
            raise ValueError(f'{png}: expected 2400x1600 or 2400x1602, got {image.size}')
        # Some driver runs include two extra physical pixels at the bottom.
        # Remove those pixels rather than distorting the 3:2 guide image.
        image = image.crop((0, 0, 2400, 1600)).convert('RGB')
        image = image.resize((900, 600), Image.Resampling.LANCZOS)
        image.save(output, 'JPEG', quality=90, optimize=True)
        records.append({
            'file': f'assets/guide/{destination}',
            'capture_png': source,
            'capture_dimensions': capture_dimensions,
            'capture_png_sha256': hashlib.sha256(png.read_bytes()).hexdigest(),
            'jpeg_sha256': hashlib.sha256(output.read_bytes()).hexdigest(),
            'jpeg_bytes': output.stat().st_size,
            'dimensions': [900, 600],
        })
    manifest = {
        'captures': records,
        'source_inputs': 'source-inputs.json',
        'conversion': 'Crop to the top-left 2400x1600 pixels, then Lanczos resize to 900x600; JPEG quality 90, optimize=True.',
        'notes': [
            'All 26 captures use scratch homes and synthetic fixtures; no real home directory or personal media is an input.',
            'AI Browser captures use only the fictional loopback catalogue and original media in this directory.',
            'People captures use only person-3 and person-7 plus their documented horizontal-mirror derivatives.',
            'The About capture used the temporary capture-only keybinding recorded in source-inputs.json; the exact source was restored and rebuilt afterwards.',
            'The in-app User Guide capture contains thumbnails from the preceding guide-image iteration, avoiding a false claim of a self-referential fixed point.',
            'No real Civitai artwork, usernames, metadata, or face photographs are intentionally included.',
        ],
    }
    output = Path(__file__).resolve().parent / 'capture-manifest.json'
    output.write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
    print(f'wrote {len(records)} guide JPEGs and {output}')


if __name__ == '__main__':
    main()
