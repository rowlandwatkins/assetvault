#!/usr/bin/env python3
"""Generate deterministic native playback attributions and licence texts."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import re
import tarfile

ROOT = Path(__file__).resolve().parent.parent
PREFIXES = ('license', 'licence', 'copying', 'copyright', 'notice', 'unlicense')
EXTRA_SUFFIXES = (
    'src/ms-use/COPYING', 'src/gzip/README.freetype', 'src/gzip/zlib.h',
    'patches/freetype-zlib.diff', 'mingw-w64-libraries/winpthreads/COPYING',
    'COPYING.MinGW-w64/COPYING.MinGW-w64.txt',
    'COPYING.MinGW-w64-runtime/COPYING.MinGW-w64-runtime.txt',
)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def license_members(archive):
    found = []
    with tarfile.open(archive, 'r:*') as package:
        for member in package:
            if not member.isfile() or not 0 < member.size <= 2 * 1024 * 1024:
                continue
            name = member.name
            lower = name.lower()
            base = name.rsplit('/', 1)[-1].lower()
            parts = name.split('/')
            if len(parts) > 2 and (re.match(r'^[vV]?\d', parts[1]) or parts[1].startswith('r')):
                relative = '/'.join(parts[2:])
            else:
                relative = '/'.join(parts[1:])
            special = any(relative.endswith(suffix) for suffix in EXTRA_SUFFIXES)
            if special or base.startswith(PREFIXES) and ('/' not in relative or '/licenses/' in lower or '/licences/' in lower):
                found.append((name, package.extractfile(member).read()))
    return found


class Builder:
    def __init__(self):
        self.records = []
        self.texts = {}

    def record(self, component, version, license_expression, platform):
        record = {'component': component, 'version': version, 'license': license_expression,
                  'platform': platform, 'evidence': [], 'gaps': []}
        self.records.append(record)
        return record

    def add(self, record, origin, data):
        if not data.strip():
            return
        digest = sha(data)
        text = self.texts.setdefault(digest, {'data': data, 'origins': set()})
        text['origins'].add(origin)
        record['evidence'].append({'origin': origin, 'sha256': digest})

    def add_archive(self, record, archive, origin):
        found = license_members(archive)
        for name, data in found:
            self.add(record, f'{origin}/{name}', data)
        if not found:
            record['gaps'].append(f'no licence-like members in {origin}')
        return len(found)

    def finish(self, output, report, review_gaps):
        unresolved = [record for record in self.records if not record['evidence']]
        lines = [
            'AssetVault — native playback attributions and licence texts',
            f"Status: {'EVIDENCE INVENTORY COMPLETE; DISTRIBUTION REVIEW OPEN' if not unresolved else 'INCOMPLETE — RELEASE HOLD'}",
            'Exact package and archive origins are recorded. This is not legal clearance or a patent licence.',
            '', '=== COMPONENT ATTRIBUTIONS ===', '',
        ]
        for record in sorted(self.records, key=lambda item: (item['platform'], item['component'], item['version'])):
            lines.append(f"[{record['platform']}] {record['component']} {record['version']} — {record['license']}")
            for evidence in record['evidence']:
                lines.append(f"  - {evidence['origin']} (SHA-256 {evidence['sha256']})")
            for gap in record['gaps']:
                lines.append(f'  - REVIEW: {gap}')
            if not record['evidence']:
                lines.append('  - UNRESOLVED: no licence evidence')
            lines.append('')
        lines.extend(['=== UNIQUE LICENCE AND NOTICE TEXTS ===', ''])
        for digest, text in sorted(self.texts.items()):
            lines.append(f'--- TEXT {digest} ---')
            for origin in sorted(text['origins']):
                lines.append(f'origin: {origin}')
            lines.append('')
            lines.append(text['data'].decode('utf-8', errors='replace'))
            lines.append('')
        if review_gaps:
            lines.extend(['=== DISTRIBUTION REVIEW GAPS ===', ''])
            lines.extend(f'- {gap}' for gap in review_gaps)
            lines.append('')
        if unresolved:
            lines.extend(['=== UNRESOLVED COMPONENTS ===', ''])
            for record in unresolved:
                lines.append(f"{record['platform']} {record['component']} {record['version']}")
            lines.append('')
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text('\n'.join(lines))
        report_data = {
            'schema': 1,
            'status': 'evidence-inventory-complete-distribution-review-open' if not unresolved else 'incomplete-release-hold',
            'components': len(self.records),
            'unique_texts': len(self.texts),
            'unresolved': [record['component'] for record in unresolved],
            'review_gaps': review_gaps,
            'records': self.records,
            'texts': [{'sha256': digest, 'origins': sorted(text['origins'])} for digest, text in sorted(self.texts.items())],
        }
        report.parent.mkdir(parents=True, exist_ok=True)
        report.write_text(json.dumps(report_data, indent=2, sort_keys=True) + '\n')
        print(f'Wrote {output} ({output.stat().st_size} bytes), {len(self.texts)} unique texts, unresolved={len(unresolved)}')
        print(f'Wrote {report}')


def source_path(cache, platform, entry):
    if entry.get('source_revision'):
        return cache / 'sources' / platform / f"{entry['formula']}-{entry['version']}.tar.gz"
    return cache / 'sources' / platform / entry['source_download'].rsplit('/', 1)[-1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mac-cache', type=Path, default=Path('/tmp/av-macos-source-cache'))
    parser.add_argument('--windows-sources', type=Path, default=Path('/tmp/av-windows-playback-artifact/sources'))
    parser.add_argument('--toolchain-cache', type=Path, default=Path('/tmp/av43.sChjDNFO/sources'))
    parser.add_argument('--output-dir', type=Path, default=ROOT / 'assets/notices')
    parser.add_argument('--report', type=Path, default=ROOT / 'docs/native-notice-inventory.json')
    args = parser.parse_args()
    builder = Builder()
    for platform, lock_name in [('golden', 'macos-playback-source-lock.json'),
                                ('sequoia', 'macos-sequoia-playback-source-lock.json')]:
        lock = json.loads((ROOT / 'docs' / lock_name).read_text())
        for entry in lock['entries']:
            name = entry['formula']
            record = builder.record(name, entry['version'], entry.get('license') or 'see recipe/SBOM', platform)
            bottle = args.mac_cache / 'bottles' / platform / f'{name}.tar'
            builder.add_archive(record, bottle, f'{platform}-bottle:{name}-{entry["version"]}')
            source = source_path(args.mac_cache, platform, entry)
            builder.add_archive(record, source, f'{platform}-source:{name}-{entry["version"]}')

    review = runpy.run_path(str(ROOT / 'scripts/playback-review.py'))
    for name, entry in review['windows_inventory']().items():
        record = builder.record(name, entry['version'], 'see original-code licence texts', 'windows')
        filename = entry['source'].rsplit('/', 1)[-1]
        if 'codeload.github.com' in entry['source'] or name == 'brotli':
            filename = f"{name}-{entry['version']}.tar.gz"
        archive = args.windows_sources / filename
        if not archive.is_file() or sha(archive.read_bytes()) != entry['sha256']:
            raise ValueError(f'Windows source mismatch: {archive}')
        for label, data in review['texts'](archive, entry['texts']).items():
            builder.add(record, f'windows-source:{name}/{label}', data)

    toolchain = json.loads((ROOT / 'docs/windows-toolchain.json').read_text())
    for name, entry in toolchain['sources'].items():
        record = builder.record(name, entry['url'].rsplit('/', 1)[-1], 'see toolchain licence texts', 'windows-toolchain')
        archive = args.toolchain_cache / entry['url'].rsplit('/', 1)[-1]
        if not archive.is_file() or sha(archive.read_bytes()) != entry['sha256']:
            raise ValueError(f'Toolchain source mismatch: {archive}')
        builder.add_archive(record, archive, f'windows-toolchain-source:{name}')

    gaps = [
        'GCC Runtime Library Exception applicability must be reviewed per runtime object; a package label is insufficient.',
        'winpthreads bootstrap objects, Intel/Regents notices and exact linked members require review.',
        'MinGW CRT/header actual use, including static startup objects and Wine-derived terms, requires link-map review.',
        'FreeType embedded zlib and required project credit must be preserved.',
        'HarfBuzz/Unicode original data, Microsoft overrides and generation inputs remain to be reconciled.',
        'Vulkan header terms and generated stubs require file-level review.',
        'Codec patents, LGPL relinking and recipient source-delivery mechanics require qualified review.',
    ]
    builder.finish(args.output_dir / 'native-playback.txt', args.report, gaps)
    # Keep platform-specific sections separate for package-notices.py.
    for platform in ('macos', 'windows'):
        selected = Builder()
        selected.records = [r for r in builder.records if
                            (platform == 'macos' and r['platform'] in ('golden', 'sequoia')) or
                            (platform == 'windows' and r['platform'] in ('windows', 'windows-toolchain'))]
        used = {evidence['sha256'] for record in selected.records for evidence in record['evidence']}
        selected.texts = {digest: text for digest, text in builder.texts.items() if digest in used}
        selected.finish(args.output_dir / f'{platform}-playback.txt', args.report.parent / f'{platform}-notice-inventory.json', gaps)


if __name__ == '__main__':
    main()
