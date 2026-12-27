#!/usr/bin/env python3
"""Check the Windows GUI subsystem and the real binary's headless stdio."""

import argparse
import json
import os
from pathlib import Path
from queue import Queue
import struct
import subprocess
from threading import Thread


def check_windows_subsystem(binary):
    with binary.open('rb') as exe:
        if exe.read(2) != b'MZ':
            raise ValueError('Missing DOS executable header')
        exe.seek(0x3c)
        pe = struct.unpack('<I', exe.read(4))[0]
        exe.seek(pe)
        if exe.read(4) != b'PE\0\0':
            raise ValueError('Missing PE executable header')
        # Skip the PE signature and 20-byte COFF header. Subsystem is at
        # byte 68 of both the PE32 and PE32+ optional header.
        exe.seek(pe + 24 + 68)
        if struct.unpack('<H', exe.read(2))[0] != 2:
            raise ValueError('Expected the Windows GUI subsystem (no console on launch)')


def check_stdio(binary):
    help_result = subprocess.run([binary, 'mcp-stdio', '--help'], capture_output=True,
                                 timeout=30, check=True)
    if not help_result.stdout.startswith(b'Usage: assetvault mcp-stdio'):
        raise ValueError('MCP help did not reach redirected stdout')

    with subprocess.Popen([binary, 'mcp-stdio'], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding='utf-8') as server:
        lines = Queue()

        def read_stdout():
            try:
                for line in server.stdout:
                    lines.put(line)
            finally:
                lines.put(None)

        Thread(target=read_stdout, daemon=True).start()

        def send(method, params, request_id=None):
            message = {'jsonrpc': '2.0', 'method': method, 'params': params}
            if request_id is not None:
                message['id'] = request_id
            server.stdin.write(json.dumps(message) + '\n')
            server.stdin.flush()
            if request_id is None:
                return None
            line = lines.get(timeout=30)
            if line is None:
                raise RuntimeError('MCP exited before its reply')
            reply = json.loads(line)
            if reply.get('id') != request_id or 'result' not in reply:
                raise ValueError(f'Unexpected MCP reply: {reply}')
            return reply['result']

        try:
            hello = send('initialize', {
                'protocolVersion': '2025-11-25', 'capabilities': {},
                'clientInfo': {'name': 'assetvault-smoke', 'version': '1'},
            }, 1)
            if hello['serverInfo']['name'] != 'assetvault':
                raise ValueError('Wrong MCP server identity')
            send('notifications/initialized', {})
            tools = send('tools/list', {}, 2)['tools']
            if not any(tool['name'] == 'list_sources' for tool in tools):
                raise ValueError('MCP tools missing')
            server.stdin.close()
            if server.wait(timeout=10):
                raise RuntimeError('MCP server exited with an error after closing stdin')
        finally:
            if server.poll() is None:
                server.kill()
                server.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    binary = parser.parse_args().binary.resolve(strict=True)
    if os.name == 'nt':
        check_windows_subsystem(binary)
    check_stdio(binary)
    print('MCP help, protocol handshake, tools/list, and stdin EOF passed.')


if __name__ == '__main__':
    main()
