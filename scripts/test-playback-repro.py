"""Offline checks for playback build evidence; no compiler or PE tooling needed."""
import hashlib
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch


TOOL = runpy.run_path(str(Path(__file__).with_name('playback-repro.py')))


class Repro(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.header = self.root / 'libplacebo-v7.387.0/3rdparty/Vulkan-Headers/include/vulkan/vulkan_core.h'
        self.header.parent.mkdir(parents=True)
        self.header.write_bytes(b'header')
        self.line = '    ../' + str(self.header.relative_to(self.root)) + '\n'

    def test_header_paths(self):
        check = TOOL['check_deps']
        args = (self.root / 'plbuild', self.header.parents[1])
        self.assertEqual(list(check(*args, self.line * 2)), ['vulkan/vulkan_core.h'])
        for line in ('', self.line + '    /usr/include/vk_video/other.h',
                     self.line + '    /usr/local/include/vulkan/vulkan_core.h'):
            with self.assertRaises(ValueError):
                check(*args, line)

    def test_linked_header(self):
        other = self.header.rename(self.root / 'external')
        self.header.symlink_to(other)
        with self.assertRaises(ValueError):
            TOOL['check_deps'](self.root / 'mpbuild', self.header.parents[1], self.line)

    def test_dependency_content_pin(self):
        with patch('subprocess.check_output', return_value=self.line):
            with self.assertRaisesRegex(ValueError, 'header set'):
                TOOL['headers'](self.root)

    def test_remove_only_scratch_rpath_before_linking(self):
        path = self.root / 'mpbuild/build.ninja'
        path.parent.mkdir()
        flag = f' -Wl,-rpath,{self.root}/runtime/lib '
        for line in (' LINK_ARGS = -shared', ' OTHER =' + flag, ' LINK_ARGS =' + flag * 2):
            path.write_text(line)
            with self.assertRaises(ValueError):
                TOOL['prepare_link'](self.root)
            self.assertEqual(path.read_text(), line)
        path.write_text(' LINK_ARGS = -shared' + flag + '-Wl,-rpath,/other\n')
        TOOL['prepare_link'](self.root)
        self.assertEqual(path.read_text(), ' LINK_ARGS = -shared -Wl,-rpath,/other\n')
        (self.root / 'alias').hardlink_to(path)
        with self.assertRaisesRegex(ValueError, 'private'):
            TOOL['prepare_link'](self.root)

    def native_pair(self, mac):
        pair = self.root / 'left', self.root / 'right'
        for directory in pair:
            (directory / 'pkgconfig').mkdir(parents=True)
            for name, target in TOOL['native_layout'](mac).items():
                if name == target:
                    (directory / name).write_bytes(name.encode())
                else:
                    (directory / name).symlink_to(target)
        return pair

    def test_native_payloads_and_inventory(self):
        left, right = self.native_pair(False)
        compare = TOOL['native']
        report = compare(left, right, False)
        self.assertEqual(sum('sha256' in value for value in report.values()), 8)
        with self.assertRaises(ValueError):
            compare(left, left, False)
        with self.assertRaises(ValueError):
            compare(left, right, True)
        (right / 'libmpv.so.2.6.0').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'independent identical'):
            compare(left, right, False)
        (right / 'extra.so').touch()
        with self.assertRaisesRegex(ValueError, 'inventory'):
            compare(left, right, False)

    def test_native_aliases(self):
        left, right = self.native_pair(True)
        compare = TOOL['native']
        self.assertEqual(compare(left, right, True)['libmpv.dylib']['target'], 'libmpv.2.dylib')
        for target in ('libplacebo.387.dylib', right / 'libmpv.2.dylib'):
            alias = right / 'libmpv.dylib'
            alias.unlink()
            alias.symlink_to(target)
            with self.assertRaisesRegex(ValueError, 'alias'):
                compare(left, right, True)

    def test_private_macos_dependency_graph(self):
        layout = TOOL['native_layout'](True, True)
        names = set(layout.values())
        self.assertEqual(len(names), 13)
        for name, target in layout.items():
            path = self.root / name
            if name == target:
                path.write_bytes(b'private')
            else:
                path.symlink_to(target)
        refs = [('LC_LOAD_DYLIB', '@loader_path/' + n) for n in names - {'libmpv.2.dylib'}]
        def loads(path):
            return refs if path.name == 'libmpv.2.dylib' else [('LC_LOAD_DYLIB', '/usr/lib/libSystem.B.dylib')]
        with patch('runpy.run_path', return_value={'loads': loads}):
            audit = TOOL['private_loads']
            self.assertEqual(set(audit(self.root)), names)
            for bad in [('LC_LOAD_DYLIB', '/opt/homebrew/lib/libharfbuzz.0.dylib'),
                        ('LC_RPATH', '/usr/lib/'), ('LC_LOAD_DYLIB', '@loader_path/../escape')]:
                refs.append(bad)
                with self.assertRaises(ValueError):
                    audit(self.root)
                refs.pop()
            refs.pop()
            with self.assertRaisesRegex(ValueError, 'graph'):
                audit(self.root)

    def test_staged_comparison(self):
        first, second = self.root / 'a', self.root / 'b'
        for folder in (first, second):
            folder.mkdir()
            (folder / 'one.dll').write_bytes(b'library')
        compare = TOOL['compare']
        with patch('runpy.run_path', return_value={'BUILT': {'one.dll'}, 'COMPILER': set(),
                                                   'imports': lambda _: ['kernel32.dll']}):
            self.assertEqual(compare(first, second)['one.dll']['sha256'],
                             hashlib.sha256(b'library').hexdigest())
            with self.assertRaises(ValueError):
                compare(first, first)
            file = second / 'one.dll'
            file.write_bytes(b'Library')
            with self.assertRaisesRegex(ValueError, 'Different DLL'):
                compare(first, second)
            file.unlink()
            with self.assertRaises(ValueError):
                compare(first, second)
            file.hardlink_to(first / 'one.dll')
            with self.assertRaises(ValueError):
                compare(first, second)


if __name__ == '__main__':
    unittest.main()
