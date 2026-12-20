"""Offline checks for the review collector. Does not require the large source cache."""
import bz2
import hashlib
import io
import json
from pathlib import Path
import runpy
import tarfile
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

TOOL = runpy.run_path(str(Path(__file__).with_name('review-windows-toolchain.py')))
LOCK = json.loads(TOOL['LOCK'].read_bytes())


class ToolchainReview(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.args = SimpleNamespace(cache=self.root, dlls=self.root, fetch=False)

    def test_exact_runtime_owners(self):
        packages = LOCK['packages']
        self.assertEqual(set(packages['mingw-w64-gcc']['dlls']),
                         {'libgcc_s_seh-1.dll', 'libstdc++-6.dll'})
        self.assertEqual(set(packages['mingw-w64-winpthreads']['dlls']), {'libwinpthread-1.dll'})
        self.assertEqual(sorted(n for p in packages.values() for n in p['dlls']),
                         sorted(TOOL['COMPILER']))

    def test_concatenated_bzip2_source_members(self):
        raw = io.BytesIO()
        with tarfile.open(fileobj=raw, mode='w') as tar:
            for name in ('first', 'second'):
                member = tarfile.TarInfo('source/' + name)
                member.size = len(name)
                tar.addfile(member, io.BytesIO(name.encode()))
        data = raw.getvalue()
        archive = self.root / 'source.tar.bz2'
        archive.write_bytes(bz2.compress(data[:1024]) + bz2.compress(data[1024:]))
        self.assertEqual(TOOL['select_sources'](archive, ['second']), {'second': b'second'})

    def test_missing_modified_and_linked_cache(self):
        wanted = hashlib.sha256(b'good').hexdigest()
        path = self.root / 'file'
        for contents in (None, b'wrong'):
            if contents:
                path.write_bytes(contents)
            with self.assertRaises(ValueError):
                TOOL['cached'](self.args, 'file', '', wanted)
        self.assertEqual(path.read_bytes(), b'wrong')
        path.write_bytes(b'good')
        (self.root / 'alias').symlink_to(path)
        with self.assertRaises(ValueError):
            TOOL['cached'](self.args, 'alias', '', wanted)

    def test_bad_download_not_published(self):
        self.args.fetch = True
        with patch('subprocess.run'), self.assertRaises(ValueError):
            TOOL['cached'](self.args, 'missing', 'https://invalid.example', '0' * 64)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_signature_status_requires_one_current_expected_primary(self):
        valid = '[GNUPG:] VALIDSIG subkey ... primary\n'
        for status in ('', valid * 2, valid.replace('primary', 'other'),
                       *[valid + '[GNUPG:] ' + flag + ' key\n'
                         for flag in ('EXPKEYSIG', 'EXPSIG', 'REVKEYSIG')]):
            with patch('subprocess.run', return_value=SimpleNamespace(stdout=status)), \
                    self.assertRaises(ValueError):
                TOOL['verify']([], self.root, 'sig', 'primary')
        with patch('subprocess.run', return_value=SimpleNamespace(stdout=valid)):
            TOOL['verify']([], self.root, 'sig', 'primary')

    def test_package_checks_recipe_source_and_dll(self):
        entry = LOCK['packages']['mingw-w64-gcc'].copy()
        name = 'mingw-w64-gcc'
        recipe = self.root / (name + '.PKGBUILD')
        recipe.write_bytes(b'upstream-digest')
        entry['recipe_sha256'] = hashlib.sha256(recipe.read_bytes()).hexdigest()
        dll = self.root / 'sample.dll'
        dll.write_bytes(b'sample')
        entry['dlls'] = {dll.name: hashlib.sha256(dll.read_bytes()).hexdigest()}
        info = (f'pkgname = {name}\npkgver = {entry["version"]}\n'
                f'pkgbuild_sha256sum = {entry["recipe_sha256"]}\n').encode()
        for metadata, source, payload in [(b'bad', 'upstream-digest', b'sample'),
                                          (info, 'other', b'sample'),
                                          (info, 'upstream-digest', b'changed')]:
            with patch.dict(TOOL['package'].__globals__, signed=lambda *_: self.root,
                            member=lambda _, path: metadata if path == '.BUILDINFO' else payload), \
                    self.assertRaises(ValueError):
                TOOL['package'](self.args, [], name, entry, {'gcc': source}, {})


if __name__ == '__main__':
    unittest.main()
