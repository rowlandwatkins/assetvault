"""Check Vulkan include paths or compare independent playback library builds."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import subprocess


def check_deps(directory, includes, records):
    found = {}
    for line in records.splitlines():
        if not line.startswith('    '):
            continue
        path = Path(line.strip())
        if path.suffix not in ('.h', '.hpp') or path.parent.name not in ('vulkan', 'vk_video'):
            continue
        key = Path(path.parent.name) / path.name
        expected = includes / key
        if (directory / path).resolve() != expected or not expected.is_file():
            raise ValueError(f'{directory.name}: unexpected Vulkan header: {path}')
        found[str(key)] = hashlib.sha256(expected.read_bytes()).hexdigest()
    if 'vulkan/vulkan_core.h' not in found:
        raise ValueError(f'{directory.name}: no Vulkan core header dependency')
    return found


# Both targets recorded the same 15 headers, independently compared with the
# pinned SDK archive. Review changes to the list as well as to the bytes.
HEADER_REPORT = '864dd3fcdd829fc2ba96e72000ae28728593442295cc81e8bed470d30d3680d1'


def encode(report):
    return json.dumps(report, sort_keys=True, indent=2) + '\n'


def headers(root):
    root = root.resolve(strict=True)
    includes = root / 'libplacebo-v7.387.0/3rdparty/Vulkan-Headers/include'
    result = {}
    for name in ('plbuild', 'mpbuild'):
        directory = root / name
        records = subprocess.check_output(['ninja', '-t', 'deps'], cwd=directory, text=True)
        result[name] = check_deps(directory, includes, records)
    if hashlib.sha256(encode(result).encode()).hexdigest() != HEADER_REPORT:
        raise ValueError('Unexpected Vulkan header set or content; review Ninja dependencies')
    return result


def prepare_link(root, build='mpbuild'):
    root = root.resolve(strict=True)
    recipe = root / build / 'build.ninja'
    if recipe.is_symlink() or recipe.parent.is_symlink() or recipe.stat().st_nlink != 1:
        raise ValueError('Expected a private mpv build recipe')
    text = recipe.read_text()
    flag = f' -Wl,-rpath,{root}/runtime/lib '
    if text.count(flag) != 1 or not any(line.lstrip().startswith('LINK_ARGS =') and flag in line
                                       for line in text.splitlines()):
        raise ValueError('Unexpected mpv link recipe; review the scratch RPATH')
    recipe.write_text(text.replace(flag, ' '))


def native_layout(mac, private=False):
    # Installed filename and linker/ABI aliases, not a relocated application bundle.
    versions = {'avcodec': '63.24.100', 'avfilter': '12.8.100', 'avformat': '63.16.100',
                'avutil': '61.19.100', 'swresample': '7.6.100', 'swscale': '10.5.100',
                'mpv': '2' if mac else '2.6.0', 'placebo': '387'}
    if private:
        versions.update(ass='9', dav1d='7', freetype='6', fribidi='0', harfbuzz='0')
    result = {}
    for stem, version in versions.items():
        def filename(suffix):
            return f'lib{stem}{suffix}.dylib' if mac else f'lib{stem}.so{suffix}'
        for suffix in ('', '.' + version.split('.')[0], '.' + version):
            result[filename(suffix)] = filename('.' + version)
    return result


def private_loads(folder):
    layout = native_layout(True, True)
    loads = runpy.run_path(str(Path(__file__).with_name('playback-bundle.py')))['loads']
    graph = {}
    pending = ['libmpv.2.dylib']
    while pending:
        name = pending.pop()
        if name in graph:
            continue
        path = folder / name
        if not path.is_file() or path.is_symlink():
            raise ValueError(f'Missing private library: {name}')
        graph[name] = []
        for kind, ref in loads(path):
            if kind == 'LC_RPATH':
                raise ValueError(f'Unexpected RPATH in {name}: {ref}')
            if ref.startswith('@loader_path/') and ref[13:] in layout:
                alias = ref[13:]
                target = layout[alias]
                if (folder / alias).resolve() != folder.resolve() / target:
                    raise ValueError(f'Redirected private library: {alias}')
                pending.append(target)
            elif not ref.startswith(('/usr/lib/', '/System/Library/')) or '..' in Path(ref).parts:
                raise ValueError(f'Unexpected private dependency in {name}: {ref}')
            graph[name].append(ref)
    if set(graph) != set(layout.values()) or {p.name for p in folder.glob('*.dylib')} != set(layout):
        raise ValueError('Incomplete or unexpected private playback graph')
    return graph


def native(first, second, mac, private=False):
    layout = native_layout(mac, private)
    metadata = {'pkgconfig', 'cmake'} if private else {'pkgconfig'}
    result = {}
    for folder in (first, second):
        if folder.is_symlink() or {p.name for p in folder.iterdir()} != set(layout) | metadata:
            raise ValueError('Unexpected native runtime/lib inventory')
        for name, target in layout.items():
            path = folder / name
            if name == target:
                if path.is_symlink() or not path.is_file() or not path.stat().st_size:
                    raise ValueError(f'Expected regular library: {name}')
            elif (not path.is_symlink() or path.readlink().name != str(path.readlink())
                  or path.resolve(strict=True) != folder.resolve() / target):
                raise ValueError(f'Unexpected native library alias: {name}')
    for name in sorted(layout):
        left, right = first / name, second / name
        if left.is_symlink():
            if left.readlink() != right.readlink():
                raise ValueError(f'Different alias: {name}')
            result[name] = {'target': str(left.readlink())}
        else:
            data = left.read_bytes()
            if left.samefile(right) or data != right.read_bytes():
                raise ValueError(f'Expected independent identical libraries: {name}')
            result[name] = {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}
    return result


def compare(first, second):
    pe = runpy.run_path(str(Path(__file__).with_name('playback-pe.py')))
    names = pe['BUILT'] | pe['COMPILER']
    for folder in (first, second):
        if folder.is_symlink() or {f.name for f in folder.iterdir()} != names:
            raise ValueError('Expected two complete staged playback inventories')
    result = {}
    for name in sorted(names):
        left, right = first / name, second / name
        if left.samefile(right) or any(p.is_symlink() or not p.is_file() or not p.stat().st_size
                                       for p in (left, right)):
            raise ValueError(f'Expected independent regular files: {name}')
        data = left.read_bytes()
        if data != right.read_bytes():
            raise ValueError(f'Different DLL bytes: {name}')
        result[name] = {'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data),
                        'imports': pe['imports'](left)}
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--headers', type=Path, metavar='BUILD')
    group.add_argument('--prepare-ass', type=Path, metavar='BUILD',
                       help='remove the scratch RPATH before linking private libass')
    group.add_argument('--prepare-link', type=Path, metavar='BUILD',
                       help='remove the scratch RPATH from the generated native mpv Ninja recipe')
    group.add_argument('--compare', type=Path, nargs=2, metavar=('DLLS_A', 'DLLS_B'))
    group.add_argument('--linux', type=Path, nargs=2, metavar=('LIB_A', 'LIB_B'))
    group.add_argument('--audit-private', type=Path, metavar='LIB')
    group.add_argument('--private-macos', type=Path, nargs=2, metavar=('LIB_A', 'LIB_B'))
    group.add_argument('--macos', type=Path, nargs=2, metavar=('LIB_A', 'LIB_B'))
    args = parser.parse_args()
    if args.prepare_link or args.prepare_ass:
        prepare_link(args.prepare_link or args.prepare_ass, 'build-libass' if args.prepare_ass else 'mpbuild')
        raise SystemExit(0)
    if args.audit_private:
        report = private_loads(args.audit_private)
    elif args.private_macos:
        report = native(*args.private_macos, mac=True, private=True)
    elif args.linux or args.macos:
        report = native(*(args.linux or args.macos), mac=bool(args.macos))
    else:
        report = headers(args.headers) if args.headers else compare(*args.compare)
    print(encode(report), end='')
