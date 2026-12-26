#!/usr/bin/env python3
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import sqlite3
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
SCRATCH = Path(os.environ.get('ASSETVAULT_SCRATCH', '/tmp/av-remove-folder-linux'))
APP = Path(os.environ.get('ASSETVAULT_APP', str(ROOT / 'target/debug/assetvault')))
CAPTURE = os.environ.get('ASSETVAULT_CAPTURE', 'scrot')
SOCKET = SCRATCH / 'driver.sock'

for preference in [SCRATCH / '.config/assetvault/display.json', SCRATCH / '.config/AssetVault/display.json']:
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


def file_hash(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def face_count(name):
    path = str((SCRATCH / 'Pictures' / name).resolve())
    connection = sqlite3.connect(SCRATCH / 'Library/Application Support/assetvault/faces.sqlite')
    count = connection.execute('SELECT COUNT(*) FROM faces WHERE path = ?', (path,)).fetchone()[0]
    connection.close()
    return count


def person_face_count(person_id):
    connection = sqlite3.connect(SCRATCH / 'Library/Application Support/assetvault/faces.sqlite')
    row = connection.execute('SELECT face_count FROM people WHERE id = ?', (person_id,)).fetchone()
    connection.close()
    return None if row is None else row[0]


def person_details(person_id):
    connection = sqlite3.connect(SCRATCH / 'Library/Application Support/assetvault/faces.sqlite')
    row = connection.execute('SELECT birth_date, death_date, profile_image FROM people WHERE id = ?', (person_id,)).fetchone()
    connection.close()
    return row


def scan_marked(name):
    path = str((SCRATCH / 'Pictures' / name).resolve())
    connection = sqlite3.connect(SCRATCH / 'Library/Application Support/assetvault/faces.sqlite')
    row = connection.execute('SELECT 1 FROM face_images WHERE path = ?', (path,)).fetchone()
    connection.close()
    return row is not None


def face_box_labels():
    reply = send('find role:button')
    return [element['label'] for element in reply['elements'] if element.get('label', '').startswith('Face ')]


def open_image(name):
    reply = send('find role:label')
    element = next(element for element in reply['elements'] if element['value'] == name)
    bounds = element['bounds']
    send(f'click {bounds["x"] + bounds["width"] / 2} {bounds["y"] + bounds["height"] / 2} count=2')
    send('wait 2500')
    capture('remove-gallery-open')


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


ORIGINALS = {path.name: file_hash(path) for path in (SCRATCH / 'Pictures').iterdir() if path.is_file()}

try:
    send('wait 5000')
    open_image('ada.jpg')
    labels = remove_current_face('remove-menu-first', 'Face 1: Ada')
    assert 'Rename person…' in labels and 'Move face to another person…' in labels, labels
    assert face_count('ada.jpg') == 1, face_count('ada.jpg')
    assert person_face_count(1) == 1, person_face_count(1)
    assert person_details(1)[:2] == ('1990-01-02', '2020-03-04'), person_details(1)
    assert face_box_labels() == ['Face 1: Ada'], face_box_labels()
    assert scan_marked('ada.jpg')
    capture('remove-after-first')

    remove_current_face('remove-menu-last', 'Face 1: Ada')
    assert face_count('ada.jpg') == 0, face_count('ada.jpg')
    assert person_face_count(1) is None, person_face_count(1)
    assert person_details(1) is None, person_details(1)
    assert face_box_labels() == [], face_box_labels()
    assert scan_marked('ada.jpg')
    capture('remove-after-last')

    send('click id:gallery-back role:button')
    send('wait 500')
    open_image('stray.jpg')
    labels = remove_current_face('remove-stray-menu', 'Face 1')
    assert labels == ['Remove face from image'], labels
    assert face_count('stray.jpg') == 0, face_count('stray.jpg')
    assert face_box_labels() == [], face_box_labels()
    assert scan_marked('stray.jpg')
    capture('remove-stray-after')
    send('click id:gallery-back role:button')
    send('wait 500')
    send('click id:workspace-people role:button')
    send('wait 1000')
    reply = send('find role:label')
    values = [element['value'] for element in reply['elements']]
    assert 'Ada' not in values, values
    assert 'Unnamed person' in values, values
    capture('remove-people-after')
    send('quit')
    app.wait(timeout=10)
finally:
    client.close()
    if app.poll() is None:
        app.terminate()
        app.wait(timeout=5)
    log.close()
for name, expected in ORIGINALS.items():
    actual = file_hash(SCRATCH / 'Pictures' / name)
    assert actual == expected, (name, expected, actual)
print(f'VERIFIED all {len(ORIGINALS)} original image files are byte-identical', flush=True)
print(f'LOG {SCRATCH / "shortcut-driver.log"}')
