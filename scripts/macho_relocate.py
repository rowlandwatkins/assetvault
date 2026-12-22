"""Relocate Homebrew's @@HOMEBREW_PREFIX@@ placeholders in bottles."""
import os
from pathlib import Path
import shutil
import struct
import subprocess

PLACEHOLDER = '@@HOMEBREW_PREFIX@@'
DYLIB_COMMANDS = {0x0c, 0x0d, 0x18, 0x1c, 0x1f, 0x20, 0x23}


def load_paths(path):
    data = path.read_bytes()
    if len(data) < 32 or struct.unpack_from('<I', data, 0)[0] != 0xfeedfacf:
        return []
    count = struct.unpack_from('<I', data, 16)[0]
    offset = 32
    result = []
    for _ in range(count):
        command, size = struct.unpack_from('<II', data, offset)
        if command in DYLIB_COMMANDS:
            string_offset = struct.unpack_from('<I', data, offset + 8)[0]
            start = offset + string_offset
            end = data.index(b'\0', start)
            result.append((command, data[start:end].decode('utf-8')))
        offset += size
    return result


def relocate_file(path, prefix, tool=None):
    path = Path(path)
    tool = tool or os.environ.get('INSTALL_NAME_TOOL') or shutil.which('install_name_tool') or shutil.which('llvm-install-name-tool')
    if not tool:
        raise RuntimeError('install_name_tool or llvm-install-name-tool is required')
    commands = load_paths(path)
    if commands:
        for command, old in commands:
            if PLACEHOLDER not in old:
                continue
            new = old.replace(PLACEHOLDER, str(prefix))
            if command == 0x0d:
                arguments = ['-id', new]
            elif command == 0x1c:
                arguments = ['-rpath', old, new]
            else:
                arguments = ['-change', old, new]
            result = subprocess.run([tool, *arguments, str(path)], text=True, capture_output=True)
            if result.returncode:
                raise RuntimeError(f'{path}: relocation failed: {result.stderr}')
        return True
    data = path.read_bytes()
    if PLACEHOLDER.encode() not in data or b'\0' in data:
        return False
    try:
        text = data.decode('utf-8')
    except UnicodeDecodeError:
        return False
    path.write_text(text.replace(PLACEHOLDER, str(prefix)))
    return True


def relocate_tree(root, prefix):
    count = 0
    for path in sorted(Path(root).rglob('*')):
        if path.is_file() and not path.is_symlink():
            count += bool(relocate_file(path, prefix))
    return count
