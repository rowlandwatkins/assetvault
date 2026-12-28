#!/usr/bin/env python3
"""Capture all 26 guide screenshots on a Mac by driving a debug build.

    capture-guide.py --app <assetvault> --vault guide-demo.pvlib --out <dir> [session ...]

Uses only the synthetic fixtures beside this file, scratch homes and a loopback
catalogue. The vault holds six of the examples and has the password "guide".
About needs the temporary keybinding in about-capture-only.diff. Never clicks
Check for Updates or Start Download. Look at every image before converting.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent


class App:
    def __init__(self, args, pictures, vault=False, extra=None):
        self.out = args.out
        self.home = Path(tempfile.mkdtemp(prefix='pvg-', dir='/tmp')).resolve()
        support = self.home / 'Library/Application Support/assetvault'
        for folder in (support, self.home / 'Library/Caches', self.home / 'Pictures', self.home / 'Documents'):
            folder.mkdir(parents=True, exist_ok=True)
        for picture in pictures:
            shutil.copy(picture, self.home / 'Pictures')
        if vault:
            target = self.home / 'Documents/guide-demo.pvlib'
            shutil.copy(args.vault, target)
            (support / 'vaults.json').write_text(json.dumps([str(target)]))
        environment = dict(
            os.environ, HOME=str(self.home), GPUI_KIT_DRIVER=f'socket:{self.home}/d.sock',
            GPUI_KIT_DRIVER_SIZE='1200x800', **(extra or {}),
        )
        self.log = (self.home / 'app.log').open('w')
        self.process = subprocess.Popen([str(args.app)], env=environment, stdout=self.log, stderr=subprocess.STDOUT)
        self.client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        for _ in range(300):
            try:
                self.client.connect(f'{self.home}/d.sock')
                break
            except OSError:
                assert self.process.poll() is None, 'the app exited early'
                time.sleep(0.1)
        self.reader = self.client.makefile('rb')
        self('wait 4000')

    def __call__(self, *commands):
        for command in commands:
            self.client.sendall(command.encode() + b'\n')
            reply = json.loads(self.reader.readline())
            assert reply.get('ok'), (command, reply)
        return reply

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.client.close()
        self.process.terminate()
        self.process.wait(timeout=10)
        self.log.close()
        shutil.rmtree(self.home)

    def find(self, query, timeout=20):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            found = self(f'find {query}')['elements']
            if found:
                return found
            time.sleep(0.2)
        raise AssertionError(f'not found: {query}')

    def text(self, value, clicks=1, dy=0, nth=0):
        """Click visible text, or `dy` points away from it (a photo above its name)."""
        end = time.monotonic() + 20
        while time.monotonic() < end:
            found = [e for e in self('find role:label')['elements'] if e.get('value') == value]
            if len(found) > nth:
                box = found[nth]['bounds']
                x, y = box['x'] + box['width'] / 2, box['y'] + box['height'] / 2 + dy
                self(f'click {x} {y} count={clicks}')
                return
            time.sleep(0.2)
        raise AssertionError(f'no text {value!r}')

    def shot(self, name, park='600 30'):
        if park:
            self(f'move {park}')
        self('wait 900', f'screenshot {self.out}/{name}.png')
        print(name, flush=True)


def examples():
    return sorted((HERE / 'examples').iterdir())


def search(app, text):
    app('key cmd-f', 'wait 300', 'key cmd-a', 'key backspace', f'type {text}', 'wait 1200')


def browser(args):
    with App(args, examples(), vault=True) as app:
        app('wait 6000')
        app.shot('01-overview')
        search(app, 'london')
        app.shot('03-search')
        app.text('01-london.jpg', dy=-80)
        app('wait 1500')
        app('click 1100 640', 'wait 1000')
        app.shot('07-map-overlay')
        app('key escape', 'wait 500')
        search(app, 'camera-exif')
        app.text('06-camera-exif.jpg', dy=-80)
        app('wait 1200', 'click label:"EXIF"')
        app.shot('06-exif')
    # Escape leaves these menus open under the driver, so each gets its own run.
    for name, button in (('02-sort', 'label:"Name" role:button'), ('08-new-menu', 'label:"New" role:button nth=0')):
        with App(args, examples(), vault=True) as app:
            app('wait 6000', f'click {button}')
            app.shot(name, park=None)


def viewers(args):
    with App(args, examples(), vault=True) as app:
        app('wait 6000')
        app.text('01-london.jpg', dy=-80)
        app('wait 500', 'key enter', 'wait 2500')
        app.shot('04-viewer')
        app('key escape', 'wait 800')
        search(app, 'torus')
        app.text('17-torus.stl', dy=-80)
        app('wait 500', 'key enter', 'wait 3000')
        app.shot('05-3d-viewer')
    with App(args, examples(), vault=True) as app:
        app('wait 4000', 'key alt-cmd-b')
        app.shot('12-about')
        app('key escape', 'wait 500', 'key cmd-5')
        app.shot('13-user-guide')
        app('key escape', 'wait 500', 'click label:"Settings"', 'wait 1000', 'scroll 600 420 0 -5000 pixel')
        app.find('label:"Check for Updates"')
        app.shot('26-settings-updates')


def vaults(args):
    with App(args, examples(), vault=True) as app:
        app('wait 4000', 'click label:"guide-demo" role:treeitem')
        app.find('label:"Unlock" role:button')
        app.shot('09-vault-unlock')
        app('type guide', 'key enter')
        app.find('label:"Lock" role:button')
        app('wait 3000')
        app.shot('10-vault-grid')
        app.text('01-london.jpg', dy=-80)
        app('wait 2000', 'click label:"Dark mode"', 'wait 800')
        app.shot('14-dark-mode')
        app('click label:"Light mode"', 'wait 800')
        app.text('01-london.jpg', dy=-80)
        app('key enter', 'wait 2500')
        app.shot('11-vault-viewer')


def people(args):
    media = HERE / 'media'
    pictures = [media / f'person-{n}{suffix}.png' for n in (3, 7) for suffix in ('', '-alt')]
    with App(args, pictures) as app:
        app('click label:"People"', 'wait 1500', 'click label:"Scan faces" role:button nth=0', 'wait 9000')
        app.shot('20-people')
        app('key cmd-1', 'wait 1500')
        app.text('person-7.png', dy=-80)
        app('wait 500', 'key enter', 'wait 3000')
        app.shot('21-people-overlay')
        app('key escape', 'wait 800')
        app.text('person-3.png', dy=-80)
        app('wait 800', 'click label:"People" role:tab', 'wait 500', 'click label:"Activity"')
        app.shot('25-activity-local-tasks')


def catalogue(args):
    space = {'ASSETVAULT_CIVITAI_MOCK': 'http://127.0.0.1:8765'}
    media = sorted((HERE / 'media').glob('*-[1-8].png'))

    def models():
        with App(args, media, extra=space) as app:
            app('click label:"AI Browser"', 'wait 9000')
            app.shot('15-ai-models')
            app('click label:"Filters"')
            app.shot('16-ai-filters')
            app('click label:"Cancel"', 'wait 800')
            app('click 280 240 count=2')  # The first model.
            app('wait 6000')
            app.shot('17-ai-details')

    def forms():
        with App(args, examples(), extra=space) as app:
            app('wait 3000', 'click label:"Settings"', 'wait 1200', 'click label:"AI Browser" role:tab')
            app.shot('18-ai-settings')
            app('key escape', 'wait 600', 'click label:"AI Browser"', 'wait 4000')
            app('click label:"Media downloads"', 'wait 1500')
            app('click 635 347', 'type avery_lab', 'click 635 437', 'type portrait')
            app('click 430 507', 'key cmd-a', 'type 1', 'click 568 507', 'key cmd-a', 'type 4')
            app('click 620 604', 'key cmd-a', 'type ~/Documents/Civitai')
            app.shot('19-ai-downloads')

    def images():
        for name, link in (('22-ai-image-tags', None), ('23-ai-tag-viewer', '1119 367'), ('24-ai-user-viewer', '1050 286')):
            with App(args, media, extra=space) as app:
                app('click label:"AI Browser"', 'wait 5000', 'click label:"Images" role:tab', 'wait 8000')
                app('click 280 240', 'wait 4000')  # The first image.
                if link:  # The portrait tag, then the creator.
                    app(f'click {link}', 'wait 7000')
                app.shot(name)

    shutil.copy(HERE / 'mock-catalogue.json', '/tmp/av-mock-data.json')
    shutil.copytree(HERE / 'media', '/tmp/av-mock-media', dirs_exist_ok=True)
    server = None
    with socket.socket() as probe:  # An earlier run's server serves the same files.
        if probe.connect_ex(('127.0.0.1', 8765)):
            server = subprocess.Popen([sys.executable, str(HERE / 'serve-mock-catalogue.py'), '--port', '8765'])
    try:
        time.sleep(1)
        with ThreadPoolExecutor(3) as pool:
            for job in [pool.submit(part) for part in (models, forms, images)]:
                job.result()
    finally:
        if server:
            server.terminate()
            server.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--app', type=Path, required=True)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    sessions = {f.__name__: f for f in (browser, viewers, vaults, people, catalogue)}
    parser.add_argument('sessions', nargs='*', default=[], help=', '.join(sessions))
    args = parser.parse_args()
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    failed = False
    with ThreadPoolExecutor(5) as pool:
        jobs = {name: pool.submit(sessions[name], args) for name in args.sessions or sessions}
        for name, job in jobs.items():
            if job.exception():
                failed = True
                print(f'{name} failed: {job.exception()!r}', flush=True)
    sys.exit(failed)


if __name__ == '__main__':
    main()
