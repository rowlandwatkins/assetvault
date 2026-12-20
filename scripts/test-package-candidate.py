"""Offline regression tests for the candidate archive and inventory checks."""
import io
from pathlib import Path
import runpy
import stat
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import warnings
import zipfile


candidate = runpy.run_path(str(Path(__file__).with_name('package-candidate.py')))
verify = candidate['verify_archive']
write = candidate['write_archive']
describe = candidate['describe']


class CandidateTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.files = {'player': b'binary', 'docs/notice': b'text'}
        self.spec = {name: describe(data) for name, data in self.files.items()}

    def test_private_frameworks_rejects_extra_missing_and_modified(self):
        folder = self.root / 'Contents/Frameworks'
        folder.mkdir(parents=True)
        names = [n for group in candidate['json'].loads(
            (candidate['ROOT'] / 'docs/multimedia.json').read_bytes())['macos-private']['libraries'].values()
                 for n in group]
        for name in [*names, 'libonnxruntime.dylib']:
            (folder / name).write_bytes(b'changed')
        check = candidate['private_frameworks']
        with self.assertRaisesRegex(ValueError, 'Changed private library'):
            check(self.root)
        extra = folder / 'libglib-2.0.0.dylib'
        extra.write_bytes(b'old')
        with self.assertRaisesRegex(ValueError, 'Unexpected private Frameworks'):
            check(self.root)
        extra.unlink()
        (folder / names[0]).unlink()
        with self.assertRaisesRegex(ValueError, 'Unexpected private Frameworks'):
            check(self.root)

    def test_private_graph_requires_local_reachable_closure(self):
        check = candidate['check_private_graph']
        prefix = '@executable_path/../Frameworks/'
        names = {'libmpv.2.dylib', 'libass.9.dylib'}
        graph = {'assetvault': [('LC_LOAD_DYLIB', prefix + 'libmpv.2.dylib')],
                 'libmpv.2.dylib': [('LC_LOAD_DYLIB', prefix + 'libass.9.dylib')],
                 'libass.9.dylib': [('LC_LOAD_DYLIB', '/usr/lib/libSystem.B.dylib')]}
        def loads(binary):
            return graph[binary.name]
        check(self.root, names, loads)
        for edges in ([], [('LC_LOAD_DYLIB', '/opt/homebrew/lib/libass.9.dylib')],
                      [('LC_RPATH', '/tmp'), ('LC_LOAD_DYLIB', prefix + 'libass.9.dylib')],
                      [('LC_LOAD_DYLIB', prefix + 'old.dylib')]):
            graph['libmpv.2.dylib'] = edges
            with self.subTest(edges=edges), self.assertRaises(ValueError):
                check(self.root, names, loads)

    def test_round_trip_and_no_overwrite(self):
        for suffix in ('zip', 'tar.gz'):
            path = self.root / ('full.' + suffix)
            write(path, self.files, self.spec)
            with self.assertRaises(FileExistsError):
                write(path, self.files, self.spec)
            verify(path, self.spec)

    def test_rejects_changed_bytes_permissions_missing_and_extra(self):
        for suffix in ('zip', 'tar.gz'):
            path = self.root / ('full.' + suffix)
            write(path, self.files, self.spec)
            for changed in (dict(self.spec, player=describe(b'edited')),
                            dict(self.spec, player=dict(self.spec['player'], mode=0o755)),
                            dict(self.spec, missing=describe(b'file')), {'player': describe(b'binary')}):
                with self.subTest(suffix=suffix, changed=changed), self.assertRaises(ValueError):
                    verify(path, changed)

    def test_zip_duplicates_and_links(self):
        path = self.root / 'full.zip'
        write(path, self.files, self.spec)
        with warnings.catch_warnings(), zipfile.ZipFile(path, 'a') as archive:
            warnings.simplefilter('ignore', UserWarning)
            archive.writestr('player', b'binary')
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            verify(path, self.spec)
        with zipfile.ZipFile(path, 'w') as archive:
            info = zipfile.ZipInfo('player')
            info.external_attr = (stat.S_IFLNK | 0o644) << 16
            archive.writestr(info, b'binary')
        with self.assertRaisesRegex(ValueError, 'Not regular'):
            verify(path, self.spec)

    def test_tar_duplicates_and_links(self):
        path = self.root / 'full.tar.gz'
        for kind, error in ((tarfile.REGTYPE, 'duplicate'), (tarfile.SYMTYPE, 'Not regular')):
            with tarfile.open(path, 'w:gz') as archive:
                for _ in range(2):
                    info = tarfile.TarInfo('player')
                    info.type = kind
                    if kind == tarfile.REGTYPE:
                        info.size = 6
                    archive.addfile(info, io.BytesIO(b'binary'))
            with self.assertRaisesRegex(ValueError, error):
                verify(path, self.spec)

    def test_input_links_are_not_followed(self):
        (self.root / 'linked').symlink_to('missing')
        with self.assertRaisesRegex(ValueError, 'Linked input'):
            candidate['tree'](self.root)

    def test_core_omissions_and_verification_ignore_rewritten_checksums(self):
        package = candidate['package']
        models = {'tags/a.onnx': b'one', 'tags/b.onnx': b'two', 'faces/c.onnx': b'three'}
        pins = {k: describe(v)['sha256'] for k, v in models.items()}
        files = {**self.files, **models}
        args = SimpleNamespace(platform='linux', out=self.root / 'output', verify=False)
        with patch.dict(package.__globals__, MODELS=pins, inputs=lambda _: (files, '', {}, {})):
            package(args)
            with self.assertRaises(FileExistsError):
                package(args)
            args.verify = True
            package(args)
            path = args.out / 'core.tar.gz'
            with tarfile.open(path) as archive:
                self.assertEqual(set(archive.getnames()), {'player', 'docs/notice', 'faces/c.onnx'})
            path.unlink()
            changed = {**self.files, 'faces/c.onnx': b'three', 'docs/notice': b'fake'}
            write(path, changed, {k: describe(v) for k, v in changed.items()})
            marker = args.out / 'SHA256SUMS'
            marker.write_text(''.join(f'{candidate["digest"](p)}  {p.name}\n'
                                      for p in sorted(args.out.iterdir()) if p != marker))
            with self.assertRaisesRegex(ValueError, 'Changed member: docs/notice'):
                package(args)

    def test_windows_packager_matches_updater_inventory(self):
        names = (candidate['ROOT'] / 'src/update/windows-playback.txt').read_text().splitlines()
        self.assertEqual(len(names), 16)
        self.assertEqual(set(names), candidate['PE']['BUILT'] | candidate['PE']['COMPILER'])

    def test_windows_source_profile_is_not_a_mac_inventory(self):
        sources = candidate['REVIEW']['windows_inventory']()
        self.assertEqual(set(sources), {'ffmpeg', 'mpv', 'libplacebo', 'libass', 'dav1d',
                                        'fribidi', 'freetype', 'harfbuzz', 'Vulkan-Headers'})
        for source in sources.values():
            self.assertEqual(set(source), {'source', 'version', 'texts', 'sha256'})


if __name__ == '__main__':
    unittest.main()
