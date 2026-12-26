#!/usr/bin/env python3
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
SCRATCH = Path(os.environ.get('ASSETVAULT_SCRATCH', '/tmp/av-remove-vault-linux'))
FIXTURE = Path(os.environ.get('ASSETVAULT_FIXTURE', str(ROOT / 'tests/fixtures/mcp/remove-face-demo.pvlib')))
APP = Path(os.environ.get('ASSETVAULT_APP', str(ROOT / 'target/debug/assetvault')))
CAPTURE = os.environ.get('ASSETVAULT_CAPTURE', 'scrot')
SOCKET = SCRATCH / 'driver.sock'

REOPEN_ONLY = os.environ.get('ASSETVAULT_REOPEN_ONLY') == '1'
if not REOPEN_ONLY:
    shutil.rmtree(SCRATCH, ignore_errors=True)
for directory in [
    SCRATCH / 'Documents',
    SCRATCH / 'Pictures',
    SCRATCH / '.config/assetvault',
    SCRATCH / 'Library/Caches',
    SCRATCH / 'Library/Application Support/assetvault',
]:
    directory.mkdir(parents=True, exist_ok=True)
if not REOPEN_ONLY:
    shutil.copy(FIXTURE, SCRATCH / 'Documents/demo.pvlib')
vault_path = str((SCRATCH / 'Documents/demo.pvlib').resolve())
for path in [SCRATCH / '.config/assetvault/vaults.json', SCRATCH / 'Library/Application Support/assetvault/vaults.json']:
    path.write_text(json.dumps([vault_path]))
preferences = {'collapsed_sections': [], 'favorite_paths': [], 'hidden_paths': []}
for path in [SCRATCH / '.config/assetvault/inspector.json', SCRATCH / 'Library/Application Support/assetvault/inspector.json']:
    path.write_text(json.dumps(preferences))
(SCRATCH / '.config/user-dirs.dirs').write_text('XDG_PICTURES_DIR="$HOME/Pictures"\n')
for preference in [SCRATCH / '.config/assetvault/display.json', SCRATCH / '.config/AssetVault/display.json', SCRATCH / 'Library/Application Support/assetvault/display.json']:
    preference.unlink(missing_ok=True)

log = (SCRATCH / 'shortcut-driver.log').open('w')
env = os.environ.copy()
env.update({
    'HOME': str(SCRATCH),
    'XDG_CONFIG_HOME': str(SCRATCH / '.config'),
    'XDG_CACHE_HOME': str(SCRATCH / 'Library/Caches'),
    'XDG_DATA_HOME': str(SCRATCH / 'Library/Application Support'),
    'GPUI_KIT_DRIVER': f'socket:{SOCKET}',
    'GPUI_KIT_DRIVER_SIZE': '1200x800',
})
app = subprocess.Popen([str(APP)], env=env, stdout=log, stderr=subprocess.STDOUT)
client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
for _ in range(100):
    if SOCKET.exists():
        try:
            client.connect(str(SOCKET))
            break
        except OSError:
            pass
    if app.poll() is not None:
        raise RuntimeError(f'AssetVault exited early: {app.returncode}')
    time.sleep(0.1)
else:
    raise RuntimeError('Driver socket did not appear')
reader = client.makefile('rb')


def send(command):
    client.sendall(command.encode() + b'\n')
    reply = reader.readline()
    if not reply:
        raise RuntimeError(f'No reply to {command!r}')
    text = reply.decode().strip()
    print(f'{command} -> {text}', flush=True)
    return json.loads(text)


def capture(name):
    path = SCRATCH / f'{name}.png'
    if CAPTURE == 'driver':
        send(f'screenshot {path}')
    else:
        tree = subprocess.check_output(['xwininfo', '-root', '-tree'], text=True)
        x, y = 100, 100
        for line in tree.splitlines():
            match = re.search(r'(\d+)x(\d+)\+(\d+)\+(\d+)', line)
            if match and (int(match[1]), int(match[2])) == (1200, 800):
                x, y = int(match[3]), int(match[4])
                break
        subprocess.run(['scrot', '-o', '-a', f'{x},{y},1200,800', str(path)], check=True)
    print(f'CAPTURE {path}', flush=True)


def wait_text(expected, role='label', timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        reply = send(f'find role:{role}')
        values = [element['value'] for element in reply['elements']]
        if expected in values:
            print(f'VERIFIED {role} value: {expected}', flush=True)
            return
        time.sleep(0.1)
    raise AssertionError(f'Missing {expected!r} in role {role}: {values!r}')


def unlock_vault():
    send('click label:"demo" role:treeitem')
    send('wait 700')
    send('click 600 414')
    send('key cmd-a' if CAPTURE == 'driver' else 'key ctrl-a')
    send('type guide')
    send('key enter')
    send('wait 5000')


def close_vault():
    reply = send('find label:"Close vault" role:button')
    element = reply['elements'][0]
    bounds = element['bounds']
    x = bounds['x'] + bounds['width'] / 2
    y = bounds['y'] + bounds['height'] / 2
    send(f'move {x} {y}')
    send(f'click {x} {y}')
    send('wait 700')


def open_image(name):
    reply = send('find role:label')
    element = next(element for element in reply['elements'] if element['value'] == name)
    bounds = element['bounds']
    send(f'click {bounds["x"] + bounds["width"] / 2} {bounds["y"] + bounds["height"] / 2} count=2')
    send('wait 2500')
    capture(f'remove-vault-{name}-open')


def face_box_labels():
    reply = send('find role:button')
    return [element['label'] for element in reply['elements'] if element.get('label', '').startswith('Face ')]


def person_card_names():
    reply = send('find role:label')
    return [
        element['value'] for element in reply['elements']
        if any(part.startswith('person-card') for part in element['path'])
    ]


def remove_current_face(capture_name, face_label):
    reply = send('find role:button')
    element = next(
        element for element in reply['elements']
        if element.get('label') == face_label or element.get('value') == face_label
    )
    bounds = element['bounds']
    send(f'click {bounds["x"] + bounds["width"] / 2} {bounds["y"] + bounds["height"] / 2} right')
    send('wait 300')
    reply = send('find role:menuitem')
    labels = [element['label'] for element in reply['elements']]
    assert 'Remove face from image' in labels, labels
    capture(capture_name)
    send('click label:"Remove face from image" role:menuitem')
    send('wait 1000')
    wait_text('Removed face from image. The original photo is unchanged.')
    return labels


def back_to_grid():
    send('click id:gallery-back role:button')
    send('wait 500')


fixture_hash = hashlib.sha256(FIXTURE.read_bytes()).hexdigest()
try:
    send('wait 5000')
    unlock_vault()
    if REOPEN_ONLY:
        open_image('first.jpg')
        assert face_box_labels() == [], face_box_labels()
        capture('remove-vault-reopen-first')
        back_to_grid()
        open_image('second.jpg')
        assert face_box_labels() == ['Face 1: Ada'], face_box_labels()
        capture('remove-vault-reopen-second')
        back_to_grid()
        open_image('stray.jpg')
        assert face_box_labels() == [], face_box_labels()
        capture('remove-vault-reopen-stray')
    else:
        open_image('first.jpg')
        assert set(face_box_labels()) == {'Face 1: Ada', 'Face 2: Ada'}, face_box_labels()
        labels = remove_current_face('remove-vault-menu-first', 'Face 1: Ada')
        assert 'Rename person…' in labels and 'Move face to another person…' in labels, labels
        assert face_box_labels() == ['Face 1: Ada'], face_box_labels()
        capture('remove-vault-after-first')

        remove_current_face('remove-vault-menu-last', 'Face 1: Ada')
        assert face_box_labels() == [], face_box_labels()
        capture('remove-vault-after-last')

        back_to_grid()
        open_image('second.jpg')
        assert face_box_labels() == ['Face 1: Ada'], face_box_labels()
        capture('remove-vault-other-person')
        back_to_grid()

        open_image('stray.jpg')
        labels = remove_current_face('remove-vault-stray-menu', 'Face 1')
        assert 'Remove face from image' in labels, labels
        assert face_box_labels() == [], face_box_labels()
        capture('remove-vault-stray-after')
        back_to_grid()

        send('click id:workspace-people role:button')
        send('wait 1000')
        assert person_card_names() == ['Ada'], person_card_names()
        capture('remove-vault-people-after')
    send('quit')
    app.wait(timeout=10)
finally:
    client.close()
    if app.poll() is None:
        app.terminate()
        app.wait(timeout=5)
    log.close()
assert hashlib.sha256(FIXTURE.read_bytes()).hexdigest() == fixture_hash
print(f'VERIFIED source fixture was not mutated: {fixture_hash}', flush=True)
print(f'LOG {SCRATCH / "shortcut-driver.log"}', flush=True)
