#!/usr/bin/env python3
"""Drive a debug build: lock a vault each way, and click beside its password box.

Needs a display (for example `xvfb-run -a -s "-screen 0 1400x1000x24"`).
"""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
APP = Path(os.environ.get('ASSETVAULT_APP', ROOT / 'target/debug/assetvault'))
MOD = 'cmd' if sys.platform == 'darwin' else 'ctrl'
SCRATCH = Path(tempfile.mkdtemp(prefix='pv-lock-', dir='/tmp')).resolve()
SHOTS = os.environ.get('ASSETVAULT_SHOTS')
CONFIG = [SCRATCH / '.config/assetvault', SCRATCH / 'Library/Application Support/assetvault']

for folder in CONFIG + [SCRATCH / 'Documents', SCRATCH / 'Pictures', SCRATCH / 'Library/Caches']:
    folder.mkdir(parents=True, exist_ok=True)
vaults = []
for name in ('demo', 'second'):
    vaults.append(SCRATCH / f'Documents/{name}.pvlib')
    shutil.copy(ROOT / 'tests/fixtures/mcp/demo.pvlib', vaults[-1])
for folder in CONFIG:
    (folder / 'vaults.json').write_text(json.dumps([str(path) for path in vaults]))
shutil.copy(ROOT / 'assets/guide/provenance/examples/01-london.jpg', SCRATCH / 'Pictures')
(SCRATCH / '.config/user-dirs.dirs').write_text('XDG_PICTURES_DIR="$HOME/Pictures"\n')

environment = dict(
    os.environ,
    HOME=str(SCRATCH),
    XDG_CONFIG_HOME=str(SCRATCH / '.config'),
    XDG_CACHE_HOME=str(SCRATCH / 'Library/Caches'),
    XDG_DATA_HOME=str(SCRATCH / 'Library/Application Support'),
    GPUI_KIT_DRIVER=f'socket:{SCRATCH}/driver.sock',
    GPUI_KIT_DRIVER_SIZE='1200x800',
)
environment.pop('WAYLAND_DISPLAY', None)
log = (SCRATCH / 'app.log').open('w')
app = subprocess.Popen([str(APP)], env=environment, stdout=log, stderr=subprocess.STDOUT)
client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)


def send(command):
    client.sendall(command.encode() + b'\n')
    reply = json.loads(reader.readline())
    assert reply.get('ok'), (command, reply)
    return reply


def elements(query):
    return send(f'find {query}')['elements']


def texts():
    return {e.get('value') or e.get('label') for e in elements('role:label')}


def until(check, what, timeout=20):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if check():
            print('ok:', what, flush=True)
            return
        time.sleep(0.1)
    shot('failure')
    raise AssertionError(f'{what}; showing {sorted(filter(None, texts()))}')


def shot(name):
    if SHOTS:
        if sys.platform == 'linux':  # The driver cannot capture here.
            subprocess.run(['scrot', '-o', f'{SHOTS}/{name}.png'], check=True)
        else:
            send(f'screenshot {SHOTS}/{name}.png')


def button(label):
    return elements(f'label:"{label}" role:button')


def unlock(name):
    send(f'click label:"{name}" role:treeitem')
    until(lambda: button('Unlock'), f'{name} asks for its password')
    send('type guide')
    send('key enter')
    until(lambda: button('Add Photos…') and not button('Unlock'), f'{name} is unlocked')


def is_locked():
    return bool(button('Unlock…')) and not button('Add Photos…') and not button('Lock')


try:
    for _ in range(200):
        try:
            client.connect(f'{SCRATCH}/driver.sock')
            break
        except OSError:
            assert app.poll() is None, 'the app exited early'
            time.sleep(0.1)
    reader = client.makefile('rb')
    send('wait 2500')

    send('click label:"demo" role:treeitem')
    until(lambda: button('Unlock'), 'the password box opens')
    send('click 440 160 count=2')  # The photo behind the dialog.
    send('wait 800')
    shot('beside-dialog')
    send('click label:"Cancel" role:button')
    send('wait 800')
    until(
        lambda: not button('Unlock') and elements('label:"demo" role:treeitem') and button('New'),
        'a click beside the dialog opens nothing behind it',
        timeout=3,
    )
    send('click label:"demo" role:treeitem')
    until(lambda: button('Unlock'), 'the password box opens again')
    send('type guide')
    send('key enter')
    until(lambda: button('Add Photos…') and not button('Unlock'), 'the password still works after it')
    shot('unlocked')

    send('click label:"Lock" role:button')
    until(is_locked, 'the Lock button locks the vault')
    shot('locked')
    send('click label:"Unlock…" role:button')
    until(lambda: button('Unlock'), 'the locked screen asks for the password')
    send('type wrong')
    send('key enter')
    send('wait 2500')
    until(lambda: button('Unlock') and not button('Add Photos…'), 'a wrong password is refused')
    send('type guide')
    send('key enter')
    until(lambda: button('Add Photos…') and not button('Unlock'), 'the right password reopens it')

    unlock('second')
    send(f'key {MOD}-l')
    until(is_locked, 'the shortcut locks the open vault')
    send('click label:"demo" role:treeitem')
    until(lambda: button('Unlock'), 'the shortcut locked the other vault too')
    send('type guide')
    send('key enter')
    until(lambda: button('Add Photos…') and not button('Unlock'), 'demo opens again')

    send('click 436 184')  # Open a vault photo full size.
    send('wait 500')
    send('key enter')
    send('wait 1500')
    until(lambda: not button('Add Photos…'), 'a vault photo opens full size')
    shot('viewer')
    send(f'key {MOD}-l')
    until(is_locked, 'locking from the full-size view returns to the locked screen')
    print('PASS')
finally:
    client.close()
    app.terminate()
    app.wait(timeout=10)
    log.close()
    shutil.rmtree(SCRATCH)
