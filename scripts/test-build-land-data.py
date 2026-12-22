#!/usr/bin/env python3
import importlib.util
import json
from pathlib import Path
import sys
import unittest

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('build_land_data', ROOT / 'scripts/build-land-data.py')
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class LandDataTests(unittest.TestCase):
    def test_pinned_geojson_reproduces_committed_land_byte_for_byte(self):
        source = ROOT / 'docs/natural-earth/ne_110m_land.geojson'
        document = json.loads(source.read_text(encoding='utf-8'))
        data, rings, points = MODULE.compact_land(document)
        self.assertEqual(rings, 128)
        self.assertEqual(points, 5143)
        self.assertEqual(data, (ROOT / 'src/media/land.txt').read_bytes())


if __name__ == '__main__':
    unittest.main()
