"""Relocate Homebrew's @@HOMEBREW_PREFIX@@ placeholders in bottles."""
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess

PLACEHOLDER = '@@HOMEBREW_PREFIX@@'
DYLIB_COMMANDS = {0x0c, 0x0d, 0x18, 0x1c, 0x1f, 0x20, 0x23}


def replacements(prefix):
    prefix = str(prefix)
    return {
        '@@HOMEBREW_PREFIX@@': prefix,
        '@@HOMEBREW_CELLAR@@': prefix + '/Cellar',
        '@@HOMEBREW_REPOSITORY@@': prefix,
        '@@HOMEBREW_LIBRARY@@': prefix + '/Library',
        '@@HOMEBREW_PERL@@': prefix + '/opt/perl/bin/perl',
        '@@HOMEBREW_JAVA@@': prefix + '/opt/openjdk/libexec',
    }


def replace_placeholders(text, prefix):
    for placeholder, replacement in sorted(replacements(prefix).items(), key=lambda item: len(item[0]), reverse=True):
        text = text.replace(placeholder, replacement)
    return text


def load_paths(path):
    data = path.read_bytes()
    if len(data) < 32 or struct.unpack_from('<I', data, 0)[0] != 0xfeedfacf:
        return []
    count = struct.unpack_from('<I', data, 16)[0]
    offset = 32
    result = []
    for _ in range(count):
        command, size = struct.unpack_from('<II', data, offset)
        command &= 0x7fffffff  # Ignore LC_REQ_DYLD when identifying the command.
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
        if any(PLACEHOLDER in old or '@@HOMEBREW_CELLAR@@' in old or '@@HOMEBREW_REPOSITORY@@' in old
               or '@@HOMEBREW_LIBRARY@@' in old or '@@HOMEBREW_PERL@@' in old or '@@HOMEBREW_JAVA@@' in old
               for _, old in commands):
            path.chmod(path.stat().st_mode | stat.S_IWUSR)
        for command, old in commands:
            new = replace_placeholders(old, prefix)
            if new == old:
                continue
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
    if b'@@HOMEBREW_' not in data or b'\0' in data:
        return False
    try:
        text = data.decode('utf-8')
    except UnicodeDecodeError:
        return False
    updated = replace_placeholders(text, prefix)
    if updated == text:
        return False
    path.chmod(path.stat().st_mode | stat.S_IWUSR)
    path.write_text(updated)
    return True


def relocate_tree(root, prefix):
    count = 0
    for path in sorted(Path(root).rglob('*')):
        if path.is_file() and not path.is_symlink():
            count += bool(relocate_file(path, prefix))
    return count
