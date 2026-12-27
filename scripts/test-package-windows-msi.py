#!/usr/bin/env python3
"""Offline checks for AssetVault's WiX authoring."""

import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import unittest
import xml.etree.ElementTree as ET


spec = importlib.util.spec_from_file_location('package_msi', Path(__file__).with_name('package-windows-msi.py'))
msi = importlib.util.module_from_spec(spec)
spec.loader.exec_module(msi)
NS = {'w': msi.WIX_NS}


class PackageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.stage = self.root / 'full & portable'
        self.files = msi.REQUIRED | {'notices/a & b.txt'}
        for name in self.files:
            path = self.stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(name, encoding='utf-8')

    def generate(self, version='0.6.0'):
        output = self.root / 'wix' / 'AssetVault.wxs'
        msi.generate(self.stage, version, output)
        return ET.parse(output)

    def test_every_payload_file_once_and_marker_outside_zip(self):
        # Exercise a noncanonical spelling on every OS, like a Windows short TEMP path.
        self.stage = self.stage / '..' / self.stage.name
        tree = self.generate()
        files = tree.findall('.//w:File', NS)
        self.assertEqual(len(files), len(self.files) + 1)
        # WiX source paths are resolved, so compare them to the resolved root.
        stage = self.stage.resolve()
        paths = {Path(file.attrib['Source']) for file in files}
        self.assertEqual({path.relative_to(stage).as_posix() for path in paths
                          if path.is_relative_to(stage)}, self.files)
        marker, = (file for file in files if file.attrib['Name'] == msi.MARKER)
        self.assertFalse(Path(marker.attrib['Source']).is_relative_to(stage))
        self.assertFalse((stage / msi.MARKER).exists())
        self.assertEqual(tree.find('.//w:Package', NS).attrib['Scope'], 'perMachine')
        self.assertIsNotNone(tree.find('.//w:StandardDirectory[@Id="ProgramFiles64Folder"]', NS))
        self.assertIsNotNone(tree.find('.//w:File[@Id="AssetVaultExe"]/w:Shortcut', NS))
        self.assertIsNotNone(tree.find('.//w:MajorUpgrade[@DowngradeErrorMessage]', NS))
        self.assertEqual({c.attrib['Id'] for c in tree.findall('.//w:Component', NS)},
                         {c.attrib['Id'] for c in tree.findall('.//w:ComponentRef', NS)})

    def test_component_identity_ignores_version_source_location_and_bytes(self):
        def identities(tree):
            return [(c.attrib['Id'], c.attrib['Guid']) for c in tree.findall('.//w:Component', NS)]

        first = self.generate()
        self.stage = self.stage.rename(self.root / 'different source')
        (self.stage / 'assetvault.exe').write_bytes(b'new binary')
        second = self.generate('0.6.1')
        self.assertEqual(identities(first), identities(second))
        self.assertEqual(first.find('.//w:Package', NS).attrib['UpgradeCode'],
                         second.find('.//w:Package', NS).attrib['UpgradeCode'])

    def test_rejects_core_only_or_already_managed_payload(self):
        marker = self.stage / msi.MARKER
        marker.touch()
        with self.assertRaisesRegex(ValueError, 'Unsafe or duplicate'):
            self.generate()
        marker.unlink()
        (self.stage / 'tags/vision_model_fp16.onnx').unlink()
        with self.assertRaisesRegex(ValueError, 'Full Windows payload is missing'):
            self.generate()

    def test_setup_chains_the_pinned_shared_runtime_before_the_msi(self):
        lock = json.loads((msi.REPO / 'docs/windows-vc-redist-lock.json').read_text())
        self.assertRegex(lock['version'], r'^14\.\d+\.\d+\.\d+$')
        self.assertRegex(lock['sha256'], r'^[a-f0-9]{64}$')
        self.assertTrue(lock['url'].startswith('https://download.visualstudio.microsoft.com/'))
        tree = ET.parse(msi.REPO / 'packaging/windows-setup.wxs')
        bundle = tree.find('w:Bundle', NS)
        self.assertEqual(bundle.get('Compressed'), 'yes')
        self.assertNotEqual(bundle.get('UpgradeCode'), str(msi.UPGRADE_CODE))
        runtime, package = bundle.find('w:Chain', NS)
        self.assertEqual(runtime.tag, f'{{{msi.WIX_NS}}}ExePackage')
        self.assertEqual(package.tag, f'{{{msi.WIX_NS}}}MsiPackage')
        # We have no right to redistribute Microsoft's file: Setup must download it.
        self.assertEqual(runtime.get('Compressed'), 'no')
        self.assertEqual(runtime.get('DownloadUrl'), '$(var.VcRedistUrl)')
        self.assertEqual(runtime.get('Permanent'), 'yes')
        self.assertEqual(runtime.get('Vital'), 'yes')
        self.assertEqual(runtime.get('DetectCondition'),
                         'VcInstalled = 1 AND VcVersion >= v$(var.VcRedistVersion)')
        searches = bundle.findall('{http://wixtoolset.org/schemas/v4/wxs/util}RegistrySearch')
        self.assertEqual({s.get('Value') for s in searches}, {'Installed', 'Version'})
        for search in searches:
            self.assertEqual(search.get('Bitness'), 'always64')
            self.assertTrue(search.get('Key').endswith(r'\Runtimes\x64'))

    def test_installer_branding_uses_project_artwork(self):
        msi_tree = self.generate()
        icon = msi_tree.find('.//w:Icon', NS)
        arp_icon = msi_tree.find('.//w:Property[@Id="ARPPRODUCTICON"]', NS)
        self.assertEqual(arp_icon.get('Value'), icon.get('Id'))
        icon_path = Path(icon.get('SourceFile'))
        self.assertEqual(icon_path, msi.APP_ICON)
        icon_bytes = icon_path.read_bytes()
        self.assertEqual(struct.unpack_from('<HHH', icon_bytes), (0, 1, 7))
        self.assertEqual({icon_bytes[6 + 16 * i] or 256 for i in range(7)},
                         {16, 24, 32, 48, 64, 128, 256})

        authoring = msi.REPO / 'packaging/windows-setup.wxs'
        bundle = ET.parse(authoring).find('w:Bundle', NS)
        ba = bundle.find('.//{http://wixtoolset.org/schemas/v4/wxs/bal}WixStandardBootstrapperApplication')

        def source_path(value):
            self.assertTrue(value.startswith('$(sys.SOURCEFILEDIR)'))
            return (authoring.parent / value.removeprefix('$(sys.SOURCEFILEDIR)')).resolve()

        self.assertEqual(source_path(bundle.get('IconSourceFile')), icon_path)
        logo_path = source_path(ba.get('LogoFile'))
        self.assertEqual(logo_path, msi.REPO / 'assets/icon-256.png')
        self.assertTrue(logo_path.read_bytes().startswith(b'\x89PNG\r\n\x1a\n'))

    def test_setup_names_the_runtime_and_reuses_the_wix_agreement_gate(self):
        authoring = msi.REPO / 'packaging/windows-setup.wxs'
        bundle = ET.parse(authoring).find('w:Bundle', NS)
        ba = bundle.find('.//{http://wixtoolset.org/schemas/v4/wxs/bal}WixStandardBootstrapperApplication')
        self.assertEqual(ba.get('Theme'), 'hyperlinkLicense')
        self.assertEqual(ba.get('LicenseUrl'), 'https://aka.ms/VCRedistLicense')
        self.assertEqual(ba.get('LocalizationFile'), '$(sys.SOURCEFILEDIR)windows-setup.en-us.wxl')
        localization = ET.parse(authoring.with_name('windows-setup.en-us.wxl'))
        values = {item.get('Id'): item.get('Value') for item in
                  localization.findall('{http://wixtoolset.org/schemas/v4/wxl}String')}
        note = values['InstallLicenseLinkText']
        self.assertIn('If needed', note)
        self.assertIn('downloads and installs the Microsoft Visual C++ v14 x64 Redistributable', note)
        self.assertIn('must accept the <a href="#">Microsoft licence terms</a>', note)
        self.assertIn('Microsoft runtime licence', values['InstallAcceptCheckbox'])

    def test_rejects_lossy_msi_versions(self):
        for value in ('0.6.0-rc.1', '0.6.0.1', '256.0.0', '0.0.65536', '0.6.00'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                msi.product_version(value)
        self.assertEqual(msi.product_version('255.255.65535'), '255.255.65535')


if __name__ == '__main__':
    unittest.main()
