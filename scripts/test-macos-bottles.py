"""Offline regression tests for the sampled Homebrew evidence collector."""
import hashlib
import io
import json
from pathlib import Path
import runpy
import struct
import tarfile
import tempfile
import unittest
import uuid

TOOL = runpy.run_path(str(Path(__file__).with_name('review-macos-bottles.py')))
IDENTITY = uuid.UUID(int=1)


def specimen():
    header = struct.pack('<8I', 0xfeedfacf, 0x100000c, 0, 6, 2, 176, 0, 0)
    segment = struct.pack('<II16s40xII', 0x19, 152, b'__TEXT', 1, 0)
    section = struct.pack('<16s16sQQI28x', b'__text', b'__TEXT', 0, 4, 208)
    identity = struct.pack('<II16s', 0x1b, 24, IDENTITY.bytes)
    return header + segment + section + identity + b'code'


class Review(unittest.TestCase):
    def test_inventory_matches_software_profile(self):
        lock = json.loads(TOOL['LOCK'].read_bytes())
        entries = TOOL['REVIEW']['inventory'](True)
        self.assertEqual(set(lock['bottles']), {k for k, v in entries.items() if 'formula_sha256' in v})
        self.assertEqual(len(lock['bottles']), 12)
        self.assertEqual(set(lock['frameworks']), {k for v in entries.values() for k in v['libraries']})
        self.assertEqual(len(lock['frameworks']), 21)
        for _, url, digest in TOOL['inputs'](lock):
            self.assertTrue(url.startswith('https://'))
            self.assertRegex(digest, r'^[0-9a-f]{64}$')

    def test_text_hash_ignores_trailing_signature_but_detects_code_change(self):
        data = specimen()
        expected = hashlib.sha256(b'code').hexdigest()
        extract = TOOL['machine_code']
        self.assertEqual(extract(data + b'extra', str(IDENTITY)), expected)
        self.assertNotEqual(extract(data[:-1] + b'x', str(IDENTITY)), expected)

    def test_wrong_identity_architecture_and_bounds(self):
        data = specimen()
        for offset, value in ((4, 7), (36, 0), (96, 3), (152, 1), (152, 300), (204, 7)):
            changed = bytearray(data)
            struct.pack_into('<I', changed, offset, value)
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                TOOL['machine_code'](bytes(changed), str(IDENTITY))
        with self.assertRaises(ValueError):
            TOOL['machine_code'](data[:-1], str(IDENTITY))

    def test_wrong_and_redirected_cache_are_not_replaced(self):
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / 'cache'
            file.write_bytes(b'wrong')
            link = Path(tmp) / 'link'
            link.symlink_to(file)
            for path, expected in ((file, b'right'), (link, b'wrong')):
                with self.assertRaises(ValueError):
                    TOOL['checked'](path, TOOL['sha'](expected))
            self.assertEqual(file.read_bytes(), b'wrong')

    def test_bottle_member_must_be_unique_and_regular(self):
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / 'bottle'
            for kind in (tarfile.SYMTYPE, tarfile.REGTYPE):
                with tarfile.open(archive, 'w:gz') as tar:
                    member = tarfile.TarInfo('sample/1/.brew/sample.rb')
                    member.size = 1
                    member.type = kind
                    tar.addfile(member, io.BytesIO(b'x'))
                    tar.addfile(member, io.BytesIO(b'x'))
                with self.assertRaisesRegex(ValueError, 'Invalid bottle member'):
                    TOOL['bottle_files'](archive, 'sample', {'version': '1', 'libraries': {}})


if __name__ == '__main__':
    unittest.main()
