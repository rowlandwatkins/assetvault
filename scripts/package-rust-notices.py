#!/usr/bin/env python3
"""Generate deterministic Rust package attributions and deduplicated licence texts."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import tomllib
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
REGISTRY = Path.home() / '.cargo/registry/src'
LICENSE_PREFIXES = ('license', 'licence', 'notice', 'copying', 'copyright', 'unlicense')
CANDIDATES = [
    'LICENSE', 'LICENSE.txt', 'LICENSE.md', 'LICENSE-MIT', 'LICENSE-APACHE',
    'LICENSE.MIT', 'LICENSE.Apache-2.0', 'COPYING', 'COPYING.txt', 'COPYING.LIB',
    'NOTICE', 'UNLICENSE', 'LICENSES/MIT.txt', 'LICENSES/Apache-2.0.txt',
    'LICENSES/GPL-2.0.txt', 'LICENSES/LGPL-2.1.txt', 'LICENSES/MPL-2.0.txt',
]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fetch(url, cache, token):
    key = sha(url.encode())
    cached = cache / f'{key}.txt'
    if cached.exists():
        return cached.read_bytes()
    headers = {'User-Agent': 'assetvault-notice-inventory'}
    if 'github.com' in url and token:
        headers['Authorization'] = f'Bearer {token}'
    request = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(request, timeout=60) as response:
        data = response.read()
    if not data.strip():
        raise ValueError(f'Empty upstream notice: {url}')
    cache.mkdir(parents=True, exist_ok=True)
    cached.write_bytes(data)
    return data


def github_repo(url):
    parsed = urllib.parse.urlparse(url)
    parts = [part for part in parsed.path.split('/') if part]
    if parsed.netloc != 'github.com' or len(parts) < 2:
        return None
    return parts[0], parts[1].removesuffix('.git')


VERSIONED_EVIDENCE = {
    ('seahash', '4.1.0'): 'https://sources.debian.org/data/main/r/rust-seahash/4.1.0-1/debian/copyright',
    # flo_curves 0.3.1 declares Apache-2.0 in Cargo.toml, but neither the
    # crate nor its tagged upstream revision includes a licence file. Attach
    # the canonical text to that declaration without inventing upstream evidence.
    ('flo_curves', '0.3.1'): 'https://spdx.org/licenses/Apache-2.0.txt',
}


def source_headers(directory):
    paths = sorted(directory.glob('src/**/*.rs'))
    if (directory / 'build.rs').exists():
        paths.append(directory / 'build.rs')
    for path in paths:
        lines = path.read_text(errors='replace').splitlines()
        block = []
        for line in lines[:120]:
            if line.lstrip().startswith('//'):
                block.append(line)
            elif block:
                break
            elif line.strip() and not line.lstrip().startswith('//'):
                break
        if block:
            text = '\n'.join(block)
            lowered = text.lower()
            if 'copyright' in lowered and ('license' in lowered or 'licence' in lowered or 'redistribution' in lowered):
                yield f'crate:{directory.name}/{path.relative_to(directory)}', text, len(text.split())


def canonical_ids(expression):
    lowered = (expression or '').lower()
    result = []
    for needle, identifier in [
        ('apache-2.0', 'Apache-2.0'), ('bsd-2-clause', 'BSD-2-Clause'),
        ('bsd-3-clause', 'BSD-3-Clause'), ('mpl-2.0', 'MPL-2.0'),
        ('mpl-1.1', 'MPL-1.1'), ('isc', 'ISC'), ('zlib', 'Zlib'),
        ('bsl-1.0', 'BSL-1.0'), ('cc0-1.0', 'CC0-1.0'),
        ('unicode-3.0', 'Unicode-3.0'), ('cdla-permissive-2.0', 'CDLA-Permissive-2.0'),
        ('unlicense', 'Unlicense'),
    ]:
        if needle in lowered:
            result.append(identifier)
    if re.search(r'\bmit\b', lowered):
        result.append('MIT')
    for needle, only, later in [('lgpl-2.1', 'LGPL-2.1-only', 'LGPL-2.1-or-later'),
                                ('lgpl-2.0', 'LGPL-2.0-only', 'LGPL-2.0-or-later'),
                                ('gpl-2.0', 'GPL-2.0-only', 'GPL-2.0-or-later'),
                                ('gpl-3.0', 'GPL-3.0-only', 'GPL-3.0-or-later')]:
        if needle in lowered:
            result.append(later if 'or-later' in lowered else only)
    return list(dict.fromkeys(result))


def upstream(record, directory, cache, token):
    manual = VERSIONED_EVIDENCE.get((record['name'], record['version']))
    if manual:
        try:
            return [(manual, fetch(manual, cache, token))]
        except Exception:
            pass
    cargo = tomllib.loads((directory / 'Cargo.toml').read_text())
    repository = cargo.get('repository') or cargo.get('package', {}).get('repository')
    vcs_path = directory / '.cargo_vcs_info.json'
    vcs = json.loads(vcs_path.read_text()) if vcs_path.exists() else {}
    sha1 = vcs.get('git', {}).get('sha1')
    subdirectory = vcs.get('path_in_vcs', '')
    owner_repo = github_repo(repository or '')
    if owner_repo:
        owner, repo = owner_repo
        refs = [sha1] if sha1 else [f"v{record['version']}", record['version']]
        paths = CANDIDATES + [f'{subdirectory}/{name}' for name in CANDIDATES if subdirectory]
        found = []
        for ref in refs:
            for path in paths:
                url = f'https://raw.githubusercontent.com/{owner}/{repo}/{ref}/{path}'
                try:
                    data = fetch(url, cache, token)
                    found.append((url, data))
                except Exception:
                    pass
            if found:
                break
        if not found and sha1:
            url = f'https://api.github.com/repos/{owner}/{repo}/git/trees/{sha1}?recursive=1'
            try:
                tree = fetch(url, cache, token)
                for item in json.loads(tree).get('tree', []):
                    path = item.get('path', '')
                    if item.get('type') == 'blob' and path.lower().startswith(LICENSE_PREFIXES) or \
                            '/licenses/' in path.lower() and path.lower().endswith(('.txt', '.md', '')):
                        raw = f'https://raw.githubusercontent.com/{owner}/{repo}/{sha1}/{path}'
                        try:
                            found.append((raw, fetch(raw, cache, token)))
                        except Exception:
                            pass
            except Exception:
                pass
        return found
    if repository and 'gitlab' in repository:
        refs = [sha1] if sha1 else [f"v{record['version']}", record['version']]
        project = urllib.parse.urlparse(repository).path.strip('/').removesuffix('.git')
        found = []
        for ref in refs:
            for path in CANDIDATES + [f'{subdirectory}/{name}' for name in CANDIDATES if subdirectory]:
                url = f'https://{urllib.parse.urlparse(repository).netloc}/{project}/-/raw/{ref}/{path}'
                try:
                    found.append((url, fetch(url, cache, token)))
                except Exception:
                    pass
            if found:
                break
        return found
    return []


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('inventory', type=Path)
    parser.add_argument('--output', type=Path, default=ROOT / 'assets/notices/rust-dependencies.txt')
    parser.add_argument('--report', type=Path, default=ROOT / 'docs/rust-notice-inventory.json')
    parser.add_argument('--cache', type=Path, default=Path('/tmp/av-rust-notice-cache'))
    parser.add_argument('--fetch', action='store_true')
    args = parser.parse_args()
    rows = json.loads(args.inventory.read_text())['dependencies']
    token = os.environ.get('GITHUB_TOKEN', '')
    records = []
    texts = {}
    unresolved = []
    counts = {'root': 0, 'nested': 0, 'readme': 0, 'upstream': 0, 'source_headers': 0, 'canonical': 0}

    def add_text(data, origin, evidence):
        if not data.strip():
            return
        digest = sha(data)
        text = texts.setdefault(digest, {'sha256': digest, 'data': data, 'origins': set()})
        text['origins'].add(origin)
        evidence.append({'origin': origin, 'sha256': digest})

    for row in rows:
        name, version = row['name'], row['version']
        directories = list(REGISTRY.glob(f'*/{name}-{version}'))
        record = {
            'name': name, 'version': version, 'license': row.get('license'),
            'checksum': row.get('checksum'), 'targets': row.get('targets', []), 'evidence': [],
        }
        if not directories:
            unresolved.append({'name': name, 'version': version, 'reason': 'registry source missing'})
            records.append(record)
            continue
        directory = directories[0]
        candidates = row.get('root_notice_candidates') or []
        for candidate in candidates:
            path = directory / candidate
            if path.is_file():
                add_text(path.read_bytes(), f'crate:{name}-{version}/{candidate}', record['evidence'])
        if record['evidence']:
            counts['root'] += 1
        else:
            for path in sorted(directory.rglob('*')):
                if path.is_file() and path.name.lower().startswith(LICENSE_PREFIXES):
                    add_text(path.read_bytes(), f'crate:{name}-{version}/{path.relative_to(directory)}', record['evidence'])
            if record['evidence']:
                counts['nested'] += 1
        if not record['evidence']:
            for path in sorted(directory.glob('README*')):
                data = path.read_bytes()
                if b'license' in data.lower() or b'copyright' in data.lower():
                    add_text(data, f'crate:{name}-{version}/{path.name}', record['evidence'])
            if record['evidence']:
                counts['readme'] += 1
        if not record['evidence'] and args.fetch:
            try:
                found = upstream(row, directory, args.cache, token)
                for url, data in found:
                    add_text(data, url, record['evidence'])
                if found:
                    counts['upstream'] += 1
            except Exception as error:
                record['upstream_error'] = str(error)
        if not record['evidence'] and args.fetch:
            short_header = False
            for origin, text, words in source_headers(directory):
                add_text(text.encode(), origin, record['evidence'])
                short_header = short_header or words < 80
            if record['evidence']:
                counts['source_headers'] += 1
            if short_header:
                remaining = set(canonical_ids(record['license']))
                if not remaining:
                    record['needs_canonical'] = True
                for identifier in sorted(remaining):
                    url = f'https://spdx.org/licenses/{identifier}.txt'
                    try:
                        add_text(fetch(url, args.cache, token), url, record['evidence'])
                        remaining.discard(identifier)
                        counts['canonical'] += 1
                    except Exception:
                        pass
                record['needs_canonical'] = bool(remaining)
        if not record['evidence'] or record.get('needs_canonical'):
            reason = 'full licence text unavailable' if record['evidence'] else 'no licence or notice evidence found'
            unresolved.append({'name': name, 'version': version, 'reason': reason})
        records.append(record)

    complete = not unresolved
    lines = [
        'AssetVault — Rust dependency attributions and licence texts',
        f"Status: {'COMPLETE EVIDENCE INVENTORY' if complete else 'INCOMPLETE — RELEASE HOLD'}",
        f'Package versions: {len(rows)}. Scope: declared target graph, including build/test dependencies; not a binary-only SBOM.',
        'Declared licence expressions are preserved; no licence choice is inferred. Exact evidence origins and SHA-256 values are recorded.',
        f"Evidence coverage: root={counts['root']}, nested={counts['nested']}, README={counts['readme']}, upstream={counts['upstream']}, source_headers={counts['source_headers']}, canonical={counts['canonical']}, unresolved={len(unresolved)}",
        '', '=== PACKAGE ATTRIBUTIONS ===', '',
    ]
    for record in sorted(records, key=lambda item: (item['name'], item['version'])):
        lines.append(f"[{record['name']} {record['version']}] licence: {record['license']}")
        lines.append(f"  crate checksum: {record['checksum']}")
        lines.append(f"  targets: {', '.join(record['targets'])}")
        for evidence in record['evidence']:
            lines.append(f"  - {evidence['origin']} (SHA-256 {evidence['sha256']})")
        if not record['evidence']:
            lines.append('  - UNRESOLVED: no evidence')
        lines.append('')
    lines.extend(['=== UNIQUE LICENCE AND NOTICE TEXTS ===', ''])
    for digest, text in sorted(texts.items()):
        lines.append(f'--- TEXT {digest} ---')
        for origin in sorted(text['origins']):
            lines.append(f'origin: {origin}')
        lines.append('')
        lines.append(text['data'].decode('utf-8', errors='replace'))
        lines.append('')
    if unresolved:
        lines.extend(['=== UNRESOLVED — RELEASE HOLD ===', ''])
        for item in unresolved:
            lines.append(f"{item['name']} {item['version']}: {item['reason']}")
        lines.append('')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    # Keep generated notices byte-stable across Git's CRLF normalization.
    # Evidence hashes above still refer to the original upstream bytes.
    # Preserve evidence bytes and hashes above, but keep generated files free
    # of trailing whitespace introduced by upstream Markdown licence texts.
    normalized = '\n'.join(lines).replace('\r\n', '\n')
    output = '\n'.join(line.rstrip() for line in normalized.split('\n')).encode('utf-8')
    args.output.write_bytes(output)
    report = {
        'schema': 1,
        'status': 'complete' if complete else 'incomplete-release-hold',
        'package_versions': len(rows),
        'unique_texts': len(texts),
        'coverage': counts,
        'unresolved': unresolved,
        'records': records,
        'texts': [{'sha256': digest, 'origins': sorted(text['origins'])} for digest, text in sorted(texts.items())],
    }
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + '\n')
    print(f"Wrote {args.output} ({args.output.stat().st_size} bytes), {len(texts)} unique texts, unresolved={len(unresolved)}")
    print(f"Wrote {args.report}")


if __name__ == '__main__':
    main()
