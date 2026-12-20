"""Offline pre-signing checks using disposable files, not production releases."""

import hashlib
import json
from pathlib import Path
import runpy
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
producer = runpy.run_path(str(ROOT / 'scripts/update-manifest.py'))
VERSION = '99.0.0'


def generate(dist):
    # Use actual published filenames as an independent reference for all six files.
    old = json.loads((ROOT / 'tests/fixtures/v0.5.2/latest.json').read_bytes())
    for entry in old['platforms'].values():
        for variant in ('core', 'full'):
            name = entry[f'{variant}_file'].replace('0.5.2', VERSION)
            (dist / name).write_bytes(name.encode())
    data = producer['encode'](producer['build'](dist, VERSION))
    (dist / 'latest.json').write_bytes(data)
    producer['verify'](dist, VERSION)
    return old, data


class ReleaseBoundary(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dist = Path(temp.name)
        self.old, self.data = generate(self.dist)

    def reject(self, data):
        (self.dist / 'latest.json').write_bytes(data)
        with self.assertRaises(ValueError):
            producer['verify'](self.dist, VERSION)

    def test_expected_routes_files_and_model_pins(self):
        new = json.loads(self.data)
        self.assertEqual(new['version'], VERSION)
        self.assertEqual(new['tag_models'], self.old['tag_models'])
        self.assertEqual(set(new['platforms']), {k + '-v2' for k in self.old['platforms']})
        for key, entry in self.old['platforms'].items():
            actual = new['platforms'][key + '-v2']
            for variant in ('core', 'full'):
                name = entry[f'{variant}_file'].replace('0.5.2', VERSION)
                self.assertEqual(actual[f'{variant}_file'], name)
                self.assertEqual(actual[f'{variant}_size'], len(name))
                self.assertEqual(actual[f'{variant}_sha256'], hashlib.sha256(name.encode()).hexdigest())

    def test_missing_mixed_and_legacy_routes(self):
        for key in self.old['platforms']:
            new = json.loads(self.data)
            routes = new['platforms']
            routes[key] = routes[key + '-v2']
            self.reject(producer['encode'](new))
            del routes[key + '-v2']
            self.reject(producer['encode'](new))
            del routes[key]
            self.reject(producer['encode'](new))

    def test_duplicate_fields_and_wrong_assets(self):
        self.reject(b'{"platforms":{},' + self.data[1:])
        self.reject(self.data.replace(b'core-windows', b'core-linux'))
        self.reject(self.data.replace(b'vision_model', b'other_model'))

    def test_changed_empty_and_missing_archive(self):
        archive = next(self.dist.glob('*.zip'))
        for data in (b'x' * archive.stat().st_size, b'', None):
            if data is None:
                archive.unlink()
            else:
                archive.write_bytes(data)
            self.reject(self.data)

    def test_legacy_and_invalid_versions(self):
        for version in ('0.5.2', '0.5.1', '0.5.3-beta', '../0.5.3'):
            with self.assertRaisesRegex(ValueError, 'release'):
                producer['build'](self.dist, version)


if __name__ == '__main__':
    unittest.main()
