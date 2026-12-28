#!/usr/bin/env python3
"""Offline checks for AssetVault's MSIX authoring."""

import importlib.util
from pathlib import Path
import re
import struct
import tempfile
import unittest
import xml.etree.ElementTree as ET


spec = importlib.util.spec_from_file_location('package_msix', Path(__file__).with_name('package-windows-msix.py'))
msix = importlib.util.module_from_spec(spec)
spec.loader.exec_module(msix)
NS = {'f': 'http://schemas.microsoft.com/appx/manifest/foundation/windows10',
      'd': 'http://schemas.microsoft.com/appx/manifest/desktop/windows10'}


class PackageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.stage = self.root / 'full & portable'
        self.output = self.root / 'msix'
        for name in msix.msi.REQUIRED:
            path = self.stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(name, encoding='utf-8')

    def generate(self, **kwargs):
        msix.generate(self.stage, '0.6.0', self.output, **kwargs)
        return ET.parse(self.output / 'AppxManifest.xml')

    def test_maps_the_payload_images_and_manifest_once(self):
        self.generate()
        lines = (self.output / 'mapping.txt').read_text(encoding='utf-8').splitlines()
        self.assertEqual(lines[0], '[Files]')
        pairs = [re.fullmatch(r'"([^"]+)" "([^"]+)"', line).groups() for line in lines[1:]]
        targets = {target.replace('\\', '/') for _, target in pairs}
        self.assertEqual(len(targets), len(pairs))
        self.assertEqual(targets, (msix.msi.REQUIRED - msix.OMITTED) | {'AppxManifest.xml', 'resources.pri'}
                         | {f'Images/{image}' for image in (*msix.IMAGES, *msix.TASKBAR)})
        self.assertTrue(msix.OMITTED < msix.msi.REQUIRED)
        self.assertFalse([t for t in targets if 'danbooru' in t or 'wd-vit' in t])
        for source, target in pairs:
            # MakePri writes this one afterwards, from the copied images.
            self.assertEqual(Path(source).is_file(), target != 'resources.pri', source)
        copied = {path.name for path in (self.output / 'resources/Images').iterdir()}
        self.assertEqual(copied, {*msix.IMAGES, *msix.TASKBAR})

    def test_taskbar_icons_cover_every_display_scale(self):
        # A 24 px taskbar icon at 100-400% scaling, each named for its real size.
        for size in (24, 30, 36, 48, 60, 72, 96):
            for theme in ('unplated', 'lightunplated'):
                self.assertIn(f'Square44x44Logo.targetsize-{size}_altform-{theme}.png', msix.TASKBAR)
        for icon in set(msix.TASKBAR.values()):
            header = icon.read_bytes()[:26]
            self.assertEqual(struct.unpack('>II', header[16:24]), (int(icon.stem),) * 2)
            self.assertEqual(header[25], 6, 'icons need transparency')

    def test_manifest_values_are_escaped_and_complete(self):
        tree = self.generate(identity=('12345Example.AssetVault', 'CN=A & "B"', 'A <B>'))
        identity = tree.find('f:Identity', NS)
        self.assertEqual(identity.attrib['Name'], '12345Example.AssetVault')
        self.assertEqual(identity.attrib['Publisher'], 'CN=A & "B"')
        self.assertEqual(identity.attrib['Version'], '0.6.0.0')
        self.assertEqual(tree.findtext('f:Properties/f:PublisherDisplayName', namespaces=NS), 'A <B>')
        self.assertNotIn('@', (self.output / 'AppxManifest.xml').read_text(encoding='utf-8'))
        self.assertEqual(tree.find('.//d:ExecutionAlias', NS).attrib['Alias'], 'prismvault.exe')
        # ONNX Runtime needs a 14.40 or newer Visual C++ runtime.
        runtime = tree.find('.//f:PackageDependency', NS).attrib
        self.assertGreaterEqual(tuple(map(int, runtime['MinVersion'].split('.'))), (14, 0, 33728, 0))

    def test_rejects_bad_input(self):
        for identity in (('a', 'CN=x', 'x'), ('bad name', 'CN=x', 'x'), ('good', 'x', 'x'), ('good', 'CN=x', ' ')):
            with self.assertRaises(ValueError):
                self.generate(identity=identity)
        with self.assertRaises(ValueError):
            msix.generate(self.stage, '0.6.0', self.stage / 'inside')
        for extra in (msix.msi.MARKER, 'AppxManifest.xml', 'resources.pri', 'images/x.png'):
            path = self.stage / extra
            path.parent.mkdir(exist_ok=True)
            path.write_text('x', encoding='utf-8')
            with self.assertRaises(ValueError):
                self.generate()
            path.unlink()
            if extra.startswith('images'):
                path.parent.rmdir()
        (self.stage / 'onnxruntime.dll').unlink()
        with self.assertRaises(ValueError):
            self.generate()


if __name__ == '__main__':
    unittest.main()
