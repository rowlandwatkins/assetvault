"""Offline tests for the multimedia review boundary. No real runtime required."""
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

TOOL = runpy.run_path(str(Path(__file__).with_name('multimedia.py')))
ROOT = TOOL['ROOT']
POLICY = json.loads(TOOL['POLICY'].read_bytes())


def sha(data):
    return hashlib.sha256(data).hexdigest()


class Multimedia(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_policy_and_owner_coverage(self):
        for name, pin in POLICY['pins'].items():
            TOOL['checked'](ROOT / name, pin)
        review = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
        mac = review['inventory'](True)
        win = review['windows_inventory']()
        for name, entry in (mac | win).items():
            self.assertTrue(POLICY['review'][name] and entry['texts'])
        self.assertEqual(sum(len(e['libraries']) for e in mac.values()), 21)
        dlls = POLICY['windows']['libraries']
        self.assertEqual(set(dlls), (set(win) - {'Vulkan-Headers'}) | {'gcc', 'winpthreads'})
        self.assertEqual(sorted(f for group in dlls.values() for f in group),
                         sorted((ROOT / 'src/update/windows-playback.txt').read_text().splitlines()))

    def test_shared_header_recipe_matches_packet(self):
        review = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
        entry = review['windows_inventory']()['Vulkan-Headers']
        recipe = (ROOT / 'scripts/build-playback.sh').read_text()
        self.assertIn(f"fetch Vulkan-Headers-{entry['version']}.tar.gz {entry['source']}", recipe)
        self.assertIn(entry['sha256'], recipe)
        self.assertNotIn(entry['sha256'], (ROOT / 'scripts/playback-mingw.sh').read_text())

    def test_pinned_evidence_and_missing_notice(self):
        notice = self.root / 'COPYING'
        notice.write_bytes(b'notice')
        index = self.root / 'SHA256SUMS'
        index.write_text(f'{sha(b"notice")}  COPYING\n')
        pin = TOOL['digest'](index)
        self.assertEqual(TOOL['evidence'](self.root, pin)['COPYING'], b'notice')
        notice.unlink()
        with self.assertRaises(ValueError):
            TOOL['evidence'](self.root, pin)
        notice.write_bytes(b'changed')
        index.write_text(f'{sha(b"changed")}  COPYING\n')
        with self.assertRaises(ValueError):
            TOOL['evidence'](self.root, pin)

    def test_evidence_rejects_duplicates_traversal_and_redirects(self):
        (self.root / 'text').write_bytes(b'x')
        (self.root / 'link').symlink_to('text')
        index = self.root / 'SHA256SUMS'
        for names in [('text', 'text'), ('../text',), ('link',)]:
            index.write_text(''.join(f'{sha(b"x")}  {name}\n' for name in names))
            with self.assertRaises(ValueError):
                TOOL['evidence'](self.root, TOOL['digest'](index))

    def test_runtime_checks_content_and_inventory(self):
        lib = self.root / 'player.dylib'
        lib.write_bytes(b'one')
        files = {'docs/macos-bottles.json': json.dumps({'frameworks': {lib.name: sha(b'one')}})}
        args = SimpleNamespace(platform='macos', runtime=self.root)
        sources = {'player': {'libraries': [lib.name]}}
        self.assertIn('player', TOOL['runtime'](args, {}, sources, files))
        lib.write_bytes(b'two')
        with self.assertRaises(ValueError):
            TOOL['runtime'](args, {}, sources, files)
        lib.write_bytes(b'one')
        (self.root / 'extra').touch()
        with self.assertRaises(ValueError):
            TOOL['runtime'](args, {}, sources, files)

    def test_private_macos_has_no_bottle_components(self):
        profile = POLICY['macos-private']
        review = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
        repro = runpy.run_path(str(ROOT / 'scripts/playback-repro.py'))
        owners = profile['libraries']
        self.assertEqual(set(owners), set(review['windows_inventory']()) - {'Vulkan-Headers'})
        names = [name for group in owners.values() for name in group]
        self.assertEqual(sorted(names), sorted(set(repro['native_layout'](True, True).values())))
        self.assertEqual(sorted(names), sorted(json.loads((ROOT / 'docs/playback-private.json').read_bytes())))
        self.assertNotIn('docs/macos-bottles.json', profile['build'])
        self.assertNotIn('docs/windows-toolchain.json', profile['build'])

    def test_source_comments_exclude_code(self):
        block = b'/*-\n * Copyright Example\n */'
        self.assertEqual(TOOL['comment'](block + b'\nint foo;'), block)
        for bad in (b'/* empty */', b'/* copyright', b'code'):
            with self.assertRaises(ValueError):
                TOOL['comment'](bad)

    def test_tar_is_repeatable_and_rechecks_streamed_bytes(self):
        source = self.root / 'sample'
        source.write_bytes(b'archive')
        files = {'sources/sample': source, 'build.sh': b'build'}
        expected = {'sources/sample': sha(b'archive'), 'build.sh': sha(b'build')}
        first, second = self.root / 'a.tar', self.root / 'b.tar'
        TOOL['write_tar'](first, files, expected.copy())
        TOOL['write_tar'](second, dict(reversed(files.items())), expected.copy())
        self.assertEqual(first.read_bytes(), second.read_bytes())
        with tarfile.open(first) as tar:
            self.assertEqual(tar.getmember('build.sh').mode, 0o755)
            self.assertEqual(tar.getmember('sources/sample').mtime, 0)
        with self.assertRaises(FileExistsError):
            TOOL['write_tar'](first, files, expected.copy())
        source.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'Changed member'):
            TOOL['write_tar'](self.root / 'c.tar', files, expected.copy())

    def test_linux_external_and_packet_substitution(self):
        exe = self.root / 'sample'
        exe.write_bytes(b'fixture')
        output = self.root / 'linux'
        output.mkdir()
        header = 'Advanced Micro Devices X86-64 [libmpv.so.2]'
        with patch('subprocess.check_output', return_value=header):
            TOOL['build'](SimpleNamespace(platform='linux', runtime=exe), output)
        self.assertFalse((output / 'REVIEW-SOURCES.tar').exists())
        catalogue = json.loads((output / 'catalogue.json').read_bytes())
        self.assertFalse(catalogue['release_ready'])
        self.assertEqual(catalogue['components']['mpv']['role'], 'external')
        copy = shutil.copytree(output, self.root / 'copy')
        TOOL['compare'](output, copy)
        (copy / 'catalogue.json').write_bytes(b'changed')
        (copy / 'SHA256SUMS').write_text(f'{sha(b"changed")}  catalogue.json\n')
        with self.assertRaises(ValueError):
            TOOL['compare'](output, copy)
        (copy / 'extra').touch()
        with self.assertRaisesRegex(ValueError, 'inventory'):
            TOOL['compare'](output, copy)
        with patch('subprocess.check_output', return_value=header + ' (RUNPATH)'):
            with self.assertRaises(ValueError):
                TOOL['system_runtime'](exe, POLICY['linux'])


if __name__ == '__main__':
    unittest.main()
