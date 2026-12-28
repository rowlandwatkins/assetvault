"""Build offline notices and verify licence files and optional source information."""
import argparse
import json
from pathlib import Path
import tarfile
import zipfile

ASSETS = Path(__file__).resolve().parents[1] / 'assets'
# Explicit inputs only: never sweep local models or unrelated files into packages.
SECTIONS = (
    ('Lucide and Feather icons (gpui-kit-assets 1.0.0)', 'notices/LUCIDE.txt'),
    ('Natural Earth 1:110m land (public domain)', 'notices/NATURAL_EARTH.txt'),
    ('Synthetic guide media and MakeHuman/MPFB notices', 'notices/GUIDE_MEDIA.txt'),
    ('YuNet face detection (OpenCV Zoo)', 'faces/licenses/yunet-LICENSE.txt'),
    ('SFace face recognition (OpenCV Zoo)', 'faces/licenses/sface-LICENSE.txt'),
    ('Semantic tag models; conversion, dataset and source review outstanding',
     'notices/TAG_MODELS.txt'),
    ('Microsoft ONNX Runtime 1.32.0', 'notices/onnxruntime-LICENSE.txt'),
    ('ONNX Runtime 1.32.0 third-party notices', 'notices/onnxruntime-ThirdPartyNotices.txt'),
    ('Rust dependency attributions and licence texts', 'notices/rust-dependencies.txt'),
    ('macOS playback attributions and licence texts', 'notices/macos-playback.txt'),
    ('Windows playback and toolchain attributions and licence texts', 'notices/windows-playback.txt'),
)

# The Mac App Store edition has no video player.
PLAYBACK = ('notices/macos-playback.txt', 'notices/windows-playback.txt')

NOTICE = 'THIRD_PARTY_NOTICES.txt'
SOURCE_OFFER = 'SOURCE-OFFER.md'


def notices(app_store=False):
    parts = ['PrismVault — third-party attributions and licence texts\n']
    rust_report = json.loads((ASSETS.parent / 'docs/rust-notice-inventory.json').read_text())
    for title, source in SECTIONS:
        if app_store and source in PLAYBACK:
            continue
        if source == 'notices/rust-dependencies.txt':
            title = f"{title} ({rust_report['package_versions']} package versions)"
        text = (ASSETS / source).read_text(encoding='utf-8')
        if not text.strip():
            raise ValueError(f'Empty notice: {source}')
        parts.append(f'\n--- {title} ---\n\n{text}\n')
    return ''.join(parts).encode('utf-8')


def verify(archive, prefix):
    expected = {
        prefix + NOTICE: notices(),
        prefix + 'LICENSE': (ASSETS.parent / 'LICENSE').read_bytes(),
        prefix + SOURCE_OFFER: (ASSETS.parent / SOURCE_OFFER).read_bytes(),
    }

    def check(name, data):
        if data.replace(b'\r\n', b'\n') != expected.pop(name).replace(b'\r\n', b'\n'):
            raise ValueError(f'{archive}: unexpected contents of {name}')

    if archive.suffix == '.zip':
        with zipfile.ZipFile(archive) as package:
            names = set(package.namelist())
            for name in list(expected):
                if name not in names:
                    if name == prefix + SOURCE_OFFER:
                        expected.pop(name)
                        continue
                    raise ValueError(f'{archive}: missing {name}')
                check(name, package.read(name))
    else:
        with tarfile.open(archive, 'r|gz') as package:
            for entry in package:
                if entry.name in expected and entry.isfile():
                    check(entry.name, package.extractfile(entry).read())
                    if not expected:
                        break
        # Source information is optional; notices and LICENSE are not.
        expected.pop(prefix + SOURCE_OFFER, None)
    if expected:
        raise ValueError(f'{archive}: missing {list(expected)}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('--verify-release', metavar='VERSION')
    parser.add_argument('--app-store', action='store_true', help='leave out the video libraries')
    args = parser.parse_args()
    if args.verify_release:
        for variant in ('', 'core-'):
            base = f'AssetVault-{args.verify_release}-{variant}'
            verify(args.directory / (base + 'windows-x86_64.zip'), '')
            verify(args.directory / (base + 'linux-x86_64.tar.gz'), 'AssetVault-linux-x86_64/')
            verify(args.directory / (base + 'macOS-arm64.zip'), 'AssetVault.app/Contents/Resources/')
    else:
        content = notices(args.app_store)
        with (args.directory / NOTICE).open('xb') as output:
            output.write(content)
