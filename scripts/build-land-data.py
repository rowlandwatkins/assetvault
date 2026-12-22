#!/usr/bin/env python3
"""Compile Natural Earth GeoJSON land rings into src/media/land.txt.

Pinned input: docs/natural-earth/ne_110m_land.geojson from natural-earth-vector
commit ca96624a56bd078437bca8184e78163e5039ad19. Python's round(value, 1)
intentionally preserves integer-versus-float formatting; this reproduces the
committed data byte-for-byte rather than merely producing equivalent geometry.

Usage: scripts/build-land-data.py <input.geojson> <output.txt>
"""
import argparse
import json
from pathlib import Path


def compact_land(document):
    lines = []
    points = 0
    for feature in document['features']:
        geometry = feature['geometry']
        if geometry['type'] == 'Polygon':
            polygons = [geometry['coordinates']]
        elif geometry['type'] == 'MultiPolygon':
            polygons = geometry['coordinates']
        else:
            raise ValueError(f"Unsupported geometry: {geometry['type']}")
        for polygon in polygons:
            for ring in polygon:
                points += len(ring)
                lines.append(' '.join(f'{round(x, 1)},{round(y, 1)}' for x, y in ring))
    return ('\n'.join(lines) + '\n').encode('utf-8'), len(lines), points


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('input', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    document = json.loads(args.input.read_text(encoding='utf-8'))
    data, rings, points = compact_land(document)
    args.output.write_bytes(data)
    print(f'wrote {rings} rings and {points} points to {args.output}')


if __name__ == '__main__':
    main()
