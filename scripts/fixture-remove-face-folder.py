#!/usr/bin/env python3
"""Build a synthetic folder fixture for individual face-removal UI tests."""
import json
from pathlib import Path
import shutil
import sqlite3
import struct
import sys
from PIL import Image, ImageDraw

SCRATCH = Path(sys.argv[1] if len(sys.argv) > 1 else '/tmp/av-remove-folder-linux')
MODEL = 'yunet-2026may+sface-int8-2021dec'
shutil.rmtree(SCRATCH, ignore_errors=True)
pictures = SCRATCH / 'Pictures'
pictures.mkdir(parents=True)


def embedding(x, y):
    values = [0.0] * 128
    values[0] = x
    values[1] = y
    return sqlite3.Binary(struct.pack('<128f', *values))


def make_image(name, boxes):
    image = Image.new('RGB', (640, 400), (55, 90, 140))
    draw = ImageDraw.Draw(image)
    for index, (x, y, w, h) in enumerate(boxes):
        draw.ellipse((x, y, x + w, y + h), fill=(220 + index * 10, 190, 160))
        draw.rectangle((x + w // 4, y + h, x + 3 * w // 4, min(400, y + h + 90)), fill=(230, 230, 230))
    draw.text((30, 30), 'SYNTHETIC ' + name, fill=(255, 255, 255))
    image.save(pictures / name, 'JPEG', quality=90)


make_image('ada.jpg', [(60, 50, 120, 120), (410, 190, 130, 130)])
make_image('unnamed.jpg', [(250, 80, 140, 140)])
make_image('stray.jpg', [(250, 80, 140, 140)])

for directory in [
    SCRATCH / '.config/assetvault',
    SCRATCH / 'Library/Caches',
    SCRATCH / 'Library/Application Support/assetvault',
    SCRATCH / '.local/share/assetvault',
]:
    directory.mkdir(parents=True, exist_ok=True)
(SCRATCH / '.config/user-dirs.dirs').write_text('XDG_PICTURES_DIR="$HOME/Pictures"\n')
preferences = {'collapsed_sections': [], 'favorite_paths': [], 'hidden_paths': []}
for path in [SCRATCH / '.config/assetvault/inspector.json', SCRATCH / 'Library/Application Support/assetvault/inspector.json']:
    path.write_text(json.dumps(preferences))
for path in [SCRATCH / '.config/assetvault/vaults.json', SCRATCH / 'Library/Application Support/assetvault/vaults.json']:
    path.write_text('[]')


def create_index(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    for suffix in ('', '-wal', '-shm'):
        Path(str(path) + suffix).unlink(missing_ok=True)
    conn = sqlite3.connect(path)
    conn.executescript('''
        CREATE TABLE face_images (path TEXT PRIMARY KEY, mtime INTEGER NOT NULL, size INTEGER NOT NULL, model TEXT NOT NULL, scanned_at INTEGER NOT NULL);
        CREATE TABLE people (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT,
            centroid BLOB NOT NULL,
            face_count INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL,
            birth_date TEXT,
            death_date TEXT,
            profile_image BLOB
        );
        CREATE TABLE faces (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL, face_index INTEGER NOT NULL, x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL, score REAL NOT NULL, embedding BLOB NOT NULL, person_id INTEGER, UNIQUE(path, face_index));
        CREATE INDEX idx_faces_path ON faces(path);
        CREATE INDEX idx_faces_person ON faces(person_id);
    ''')
    conn.execute(
        'INSERT INTO people(id, name, centroid, face_count, created_at, birth_date, death_date, profile_image) VALUES (1, "Ada", ?, 2, 0, "1990-01-02", "2020-03-04", ?)',
        (embedding(1.0, 0.0), sqlite3.Binary(b'\xff\xd8\xff\xd9')),
    )
    conn.execute(
        'INSERT INTO people(id, name, centroid, face_count, created_at) VALUES (2, NULL, ?, 1, 0)',
        (embedding(0.0, 1.0),),
    )
    rows = [
        ('ada.jpg', 0, 60, 50, 120, 120, 1),
        ('ada.jpg', 1, 410, 190, 130, 130, 1),
        ('unnamed.jpg', 0, 250, 80, 140, 140, 2),
        ('stray.jpg', 0, 250, 80, 140, 140, None),
    ]
    for name, index, x, y, w, h, person in rows:
        path = (pictures / name).resolve()
        stat = path.stat()
        conn.execute(
            'INSERT INTO face_images(path, mtime, size, model, scanned_at) VALUES (?, ?, ?, ?, 0) '
            'ON CONFLICT(path) DO NOTHING',
            (str(path), stat.st_mtime_ns // 1_000_000, stat.st_size, MODEL),
        )
        conn.execute(
            'INSERT INTO faces(path, face_index, x, y, w, h, score, embedding, person_id) VALUES (?, ?, ?, ?, ?, ?, 0.99, ?, ?)',
            (str(path), index, x, y, w, h, embedding(1.0, 0.0) if person == 1 else embedding(0.0, 1.0), person),
        )
    conn.commit()
    conn.close()


create_index(SCRATCH / 'Library/Application Support/assetvault/faces.sqlite')
create_index(SCRATCH / '.local/share/assetvault/faces.sqlite')
(SCRATCH / 'expected.json').write_text(json.dumps({'mode': 'remove', 'people': ['Ada', 'Unnamed person']}, indent=2))
print(f'FIXTURE remove {SCRATCH}')
