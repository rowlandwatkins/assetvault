#!/usr/bin/env python3
"""Generate an MSIX manifest and MakeAppx mapping from the full Windows ZIP payload."""

import argparse
import importlib.util
from pathlib import Path
import re
import shutil
import tomllib
from xml.sax.saxutils import escape


REPO = Path(__file__).resolve().parents[1]
SOURCES = REPO / 'packaging/msix'
IMAGES = ('StoreLogo.png', 'Square44x44Logo.png', 'Square150x150Logo.png')
# Without these, Windows puts the icon on a square of the user's accent colour in
# the taskbar. It finds them by name through resources.pri, which MakePri builds.
TASKBAR = {f'Square44x44Logo.targetsize-{icon.stem}_altform-{theme}.png': icon
           for icon in sorted((SOURCES / 'taskbar').glob('*.png')) for theme in ('unplated', 'lightunplated')}
# The Store edition never loads these. Keep test-windows-msix.ps1 in step.
OMITTED = {'tags/wd-vit-tagger-v3.onnx', 'tags/danbooru_tags.csv',
           'tags/licenses/wd-vit-tagger-v3-LICENSE.txt'}
# Placeholders for tests. Partner Center assigns the real values.
TEST_IDENTITY = ('PrismVault.Rehearsal', 'CN=PrismVault MSIX rehearsal', 'PrismVault rehearsal')

_spec = importlib.util.spec_from_file_location('package_msi', Path(__file__).with_name('package-windows-msi.py'))
msi = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(msi)


def generate(stage, version, output, identity=TEST_IDENTITY):
    """Write AppxManifest.xml, mapping.txt and the images into `output`, outside the payload.

    MakePri must then index `output`/resources as `output`/resources.pri.
    """
    version = msi.product_version(version)
    name, publisher, publisher_name = identity
    if not re.fullmatch(r'[A-Za-z0-9.-]{3,50}', name):
        raise ValueError('Package identity name must be 3-50 letters, digits, dots or hyphens')
    if not publisher.startswith('CN=') or not publisher_name.strip():
        raise ValueError('Publisher must start with CN=, and the publisher name must not be empty')
    stage, output = stage.resolve(), output.resolve()
    if not stage.is_dir() or output.is_relative_to(stage):
        raise ValueError('Use an existing payload and an output folder outside that payload')

    files, seen = {}, {'appxmanifest.xml'}
    images = {f'Images/{image}': SOURCES / image for image in IMAGES}
    images |= {f'Images/{image}': source for image, source in TASKBAR.items()}
    for path in sorted(stage.rglob('*')):
        relative = path.relative_to(stage).as_posix()
        key = relative.lower()
        if (key in seen or key in (msi.MARKER, 'resources.pri') or key.split('/')[0] == 'images'
                or path.is_symlink() or path.is_junction()):
            raise ValueError(f'Unsafe or duplicate payload entry: {relative}')
        seen.add(key)
        if path.is_file():
            files[relative] = path
        elif not path.is_dir():
            raise ValueError(f'Not a regular payload file: {relative}')
    if missing := msi.REQUIRED - files.keys():
        raise ValueError(f'Full Windows payload is missing: {", ".join(sorted(missing))}')

    files = {name: path for name, path in files.items() if name not in OMITTED}

    text = (SOURCES / 'AppxManifest.xml.in').read_text(encoding='utf-8')
    for key, value in (('IDENTITY_NAME', name), ('PUBLISHER', publisher),
                       ('PUBLISHER_NAME', publisher_name), ('VERSION', version)):
        text = text.replace(f'@{key}@', escape(value, {'"': '&quot;'}))
    output.mkdir(parents=True, exist_ok=True)
    manifest = output / 'AppxManifest.xml'
    manifest.write_text(text, encoding='utf-8')

    resources = output / 'resources'
    for target, source in images.items():
        (resources / target).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, resources / target)

    lines = ['[Files]']
    generated = {'AppxManifest.xml': manifest, 'resources.pri': output / 'resources.pri'}
    for target, source in sorted((files | images | generated).items()):
        target = target.replace('/', '\\')
        lines.append(f'"{source}" "{target}"')
    (output / 'mapping.txt').write_text('\n'.join(lines) + '\n', encoding='utf-8')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('stage', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--identity', nargs=3, metavar=('NAME', 'PUBLISHER', 'PUBLISHER_NAME'),
                        default=TEST_IDENTITY, help='values assigned by Partner Center')
    args = parser.parse_args()
    version = tomllib.loads((REPO / 'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
    try:
        generate(args.stage, version, args.output, args.identity)
    except ValueError as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
