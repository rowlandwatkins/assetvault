#!/usr/bin/env python3
"""Generate WiX source from the staged full Windows ZIP payload."""

import argparse
from pathlib import Path
import re
import tomllib
import uuid
import xml.etree.ElementTree as ET


WIX_NS = 'http://wixtoolset.org/schemas/v4/wxs'
UPGRADE_CODE = uuid.UUID('91fb801c-f89e-4b26-a80c-232537f3d360')
MARKER = 'assetvault-msi.txt'
REPO = Path(__file__).resolve().parents[1]
APP_ICON = REPO / 'packaging/assetvault.ico'
REQUIRED = {
    'assetvault.exe', 'onnxruntime.dll', 'README.md', 'LICENSE', 'SOURCE-OFFER.md',
    'THIRD_PARTY_NOTICES.txt', 'faces/README.md', 'faces/NOTICES.md',
    'faces/face_detection_yunet_2026may.onnx',
    'faces/face_recognition_sface_2021dec_int8.onnx',
    'faces/licenses/yunet-LICENSE.txt', 'faces/licenses/sface-LICENSE.txt',
    'tags/vision_model_fp16.onnx', 'tags/wd-vit-tagger-v3.onnx', 'tags/labels.bin',
    'tags/labels.txt', 'tags/danbooru_tags.csv', 'tags/README.md',
    'tags/licenses/wd-vit-tagger-v3-LICENSE.txt',
    *(REPO / 'src/update/windows-playback.txt').read_text().splitlines(),
}


def product_version(version):
    if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', version):
        raise ValueError('MSI requires a stable three-part Cargo version')
    if any(int(part) > limit for part, limit in zip(version.split('.'), (255, 255, 65535))):
        raise ValueError('Cargo version exceeds Windows Installer version limits')
    return version


def stable_id(kind, path):
    # Windows paths are case insensitive. Keep component identities fixed when
    # bytes, source directory, version, or enumeration order change.
    return uuid.uuid5(UPGRADE_CODE, f'{kind}:{path.lower()}')


def generate(stage, version, output):
    version = product_version(version)
    stage, output = stage.resolve(), output.resolve()
    if not stage.is_dir() or output.is_relative_to(stage):
        raise ValueError('Use an existing payload and a WiX output outside that payload')

    files = {}
    seen = set()
    for path in sorted(stage.rglob('*')):
        relative = path.relative_to(stage).as_posix()
        key = relative.lower()
        if key in seen or key == MARKER or path.is_symlink() or path.is_junction():
            raise ValueError(f'Unsafe or duplicate payload entry: {relative}')
        seen.add(key)
        if path.is_file():
            files[relative] = path
        elif not path.is_dir():
            raise ValueError(f'Not a regular payload file: {relative}')
    if missing := REQUIRED - files.keys():
        raise ValueError(f'Full Windows payload is missing: {", ".join(sorted(missing))}')

    output.parent.mkdir(parents=True, exist_ok=True)
    marker = output.with_suffix('.msi-marker.txt')
    marker.write_text('Managed by Windows Installer. Update AssetVault using a newer MSI.\n', encoding='utf-8')
    files[MARKER] = marker

    wix = ET.Element('Wix', xmlns=WIX_NS)
    package = ET.SubElement(wix, 'Package', Name='AssetVault', Manufacturer='AssetVault',
                            Version=version, Scope='perMachine', UpgradeCode=str(UPGRADE_CODE))
    ET.SubElement(package, 'Icon', Id='AssetVault.ico', SourceFile=str(APP_ICON))
    ET.SubElement(package, 'Property', Id='ARPPRODUCTICON', Value='AssetVault.ico')
    ET.SubElement(package, 'MajorUpgrade', Schedule='afterInstallInitialize',
                  DowngradeErrorMessage='A newer version of AssetVault is already installed.')
    ET.SubElement(package, 'MediaTemplate', EmbedCab='yes')
    program_files = ET.SubElement(package, 'StandardDirectory', Id='ProgramFiles64Folder')
    directories = {'': ET.SubElement(program_files, 'Directory', Id='INSTALLFOLDER', Name='AssetVault')}
    ET.SubElement(package, 'StandardDirectory', Id='ProgramMenuFolder')
    feature = ET.SubElement(package, 'Feature', Id='AssetVault', Title='AssetVault', Level='1')

    def directory(parts):
        key = '/'.join(parts)
        if key not in directories:
            directories[key] = ET.SubElement(directory(parts[:-1]), 'Directory',
                                             Id=f'Dir_{stable_id("directory", key).hex}', Name=parts[-1])
        return directories[key]

    def component(parent, name):
        guid = stable_id('component', name)
        ident = f'Cmp_{guid.hex}'
        ET.SubElement(feature, 'ComponentRef', Id=ident)
        return ET.SubElement(parent, 'Component', Id=ident, Guid=str(guid), Bitness='always64')

    for relative, source in sorted(files.items()):
        *parts, filename = relative.split('/')
        file_id = 'AssetVaultExe' if relative == 'assetvault.exe' else f'File_{stable_id("file", relative).hex}'
        file = ET.SubElement(component(directory(parts), f'file/{relative}'), 'File',
                             Id=file_id, Name=filename, Source=str(source), KeyPath='yes')
        if relative == 'assetvault.exe':
            ET.SubElement(file, 'Shortcut', Id='StartMenuShortcut', Name='AssetVault',
                          Directory='ProgramMenuFolder', Advertise='yes', WorkingDirectory='INSTALLFOLDER')
    ET.indent(wix)
    ET.ElementTree(wix).write(output, encoding='utf-8', xml_declaration=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('stage', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    version = tomllib.loads((REPO / 'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
    try:
        generate(args.stage, version, args.output)
    except ValueError as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
