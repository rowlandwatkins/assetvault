#!/usr/bin/env python3
"""Check a debug App Store build in Apple's sandbox, on a logged-in Mac.

    scripts/build-app-store.sh debug && scripts/test-app-store.py

Runs a copy under its own bundle identifier, so an installed PrismVault and its
settings are untouched. Opening the vault file with the app stands in for the
file picker: both make macOS grant access to that one file until the app quits.
"""
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / 'target/app-store/PrismVault.app'
ENTITLEMENTS = ROOT / 'target/app-store/entitlements.plist'
# Short, because the driver's socket path has to fit in 104 bytes.
BUNDLE = f'me.pvtrial{os.getpid()}'
CONTAINER = Path.home() / 'Library/Containers' / BUNDLE
DATA = CONTAINER / 'Data'
SETTINGS = DATA / 'Library/Application Support/assetvault'
# Outside Pictures, and not a place every sandboxed app can read.
SCRATCH = Path(tempfile.mkdtemp(prefix='.pv-store-', dir=Path.home())).resolve()
VAULT = SCRATCH / 'demo.pvlib'
trial = SCRATCH / 'PrismVaultTrial.app'
binary = trial / 'Contents/MacOS/assetvault'


def run(*command):
    return subprocess.run([str(c) for c in command], check=True, capture_output=True, text=True).stdout


def running():
    found = subprocess.run(['pgrep', '-f', str(binary)], capture_output=True, text=True)
    return [int(pid) for pid in found.stdout.split()]


class Session:
    def __init__(self, *files):
        path = DATA / 'd.sock'
        path.unlink(missing_ok=True)
        run('open', '-n', '-a', trial, '--env', f'GPUI_KIT_DRIVER=socket:{path}',
            '--env', 'GPUI_KIT_DRIVER_SIZE=1200x800', *files)
        self.client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.client.settimeout(30)
        for _ in range(150):
            try:
                self.client.connect(str(path))
                break
            except OSError:
                time.sleep(0.1)
        else:
            sys.exit('the app did not start')
        self.reader = self.client.makefile('rb')
        self.send('wait 2000')

    def send(self, command):
        self.client.sendall(command.encode() + b'\n')
        reply = json.loads(self.reader.readline())
        assert reply.get('ok'), (command, reply)
        return reply

    def has(self, label):
        return bool(self.send(f'find label:"{label}" role:button')['elements'])

    def unlocks(self):
        self.send('click label:"demo" role:treeitem')
        self.send('wait 500')
        self.send('type guide')
        self.send('key enter')
        for _ in range(60):
            if self.has('Add Photos…'):
                return True
            time.sleep(0.1)
        return False

    def quit(self):
        self.client.close()
        for pid in running():
            os.kill(pid, signal.SIGTERM)
        for _ in range(50):
            if not running():
                return
            time.sleep(0.1)
        sys.exit('the app did not quit')


try:
    run('ditto', APP, trial)
    run('/usr/libexec/PlistBuddy', '-c', f'Set :CFBundleIdentifier {BUNDLE}', trial / 'Contents/Info.plist')
    run('codesign', '--force', '--sign', '-', '--entitlements', ENTITLEMENTS, trial)
    shutil.copy(ROOT / 'tests/fixtures/mcp/demo.pvlib', VAULT)

    # The first launch creates the container.
    assert run(binary, '--edition').strip() == 'store'
    refused = subprocess.run([binary, 'mcp-stdio'], capture_output=True, text=True)
    assert refused.returncode == 2 and 'does not include' in refused.stderr, refused
    print('ok: the Store edition, without the MCP server')
    SETTINGS.mkdir(parents=True, exist_ok=True)
    (SETTINGS / 'vaults.json').write_text(json.dumps([str(VAULT)]))

    app = Session()
    assert not app.unlocks(), 'the sandbox should refuse a vault nobody picked'
    app.quit()
    assert not (SETTINGS / 'vault-access.json').exists()
    print('ok: a vault nobody picked stays closed')

    app = Session(VAULT)
    assert app.unlocks(), 'a picked vault should open'
    app.quit()
    saved = json.loads((SETTINGS / 'vault-access.json').read_text())
    assert list(saved) == [str(VAULT)], list(saved)
    print('ok: a picked vault opens and its access is saved')

    app = Session()
    assert app.unlocks(), 'the vault should reopen after a restart'
    app.send('key cmd-l')
    app.send('wait 500')
    assert not app.has('Add Photos…') and app.unlocks(), 'it should unlock again after locking'
    app.quit()
    print('ok: it reopens after a restart, and after locking')
    print('PASS')
finally:
    for pid in running():
        os.kill(pid, signal.SIGKILL)
    shutil.rmtree(SCRATCH)
    shutil.rmtree(CONTAINER, ignore_errors=True)
    if CONTAINER.exists():
        print(f'Left behind (macOS protects it): {CONTAINER}')
