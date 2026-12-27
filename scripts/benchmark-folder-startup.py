#!/usr/bin/env python3
"""Measure warm folder startup on macOS with GPUI's offscreen driver and Pillow."""

import argparse
import json
import os
from pathlib import Path
import select
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

from PIL import Image


def capture_has_photo(path):
    # Strongly pink fixture tiles cannot be confused with the browser chrome.
    with Image.open(path) as image:
        width, height = image.size
        grid = image.crop((width // 5, height // 6, 4 * width // 5, 3 * height // 4))
        rgb = iter(grid.convert('RGB').resize((48, 24)).tobytes())
        return sum(r > 155 and g < 95 and 80 < b < 170 for r, g, b in zip(rgb, rgb, rgb)) > 12


def run(binary, home, log, image, *, warmup=False):
    env = dict(os.environ, HOME=str(home), GPUI_KIT_DRIVER='stdin',
               GPUI_KIT_DRIVER_SIZE='1200x800')
    env.pop('GPUI_KIT_DRIVER_FOREGROUND', None)
    started = time.monotonic()
    with log.open('wb') as stderr, subprocess.Popen(
        [binary], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr,
    ) as process:
        assert process.stdin is not None and process.stdout is not None
        def command(value):
            process.stdin.write((value + '\n').encode())
            process.stdin.flush()
            if not select.select([process.stdout], [], [], 30)[0]:
                raise TimeoutError(f'No GPUI reply to {value}; see {log}')
            reply = process.stdout.readline()
            if not reply:
                raise RuntimeError(f'AssetVault quit before replying; see {log}')
            return json.loads(reply)

        try:
            first_window = None
            while time.monotonic() - started < 45:
                reply = command(f'screenshot {image}')
                sampled = time.monotonic() - started
                if reply.get('ok'):
                    if first_window is None:
                        first_window = sampled
                    if capture_has_photo(image):
                        if warmup:
                            # Let the bounded startup index persist. A partially
                            # populated thumbnail cache still measures a warm first screen.
                            time.sleep(1)
                        return first_window, sampled
                time.sleep(0.04)
            raise TimeoutError(f'No synthetic thumbnail appeared; see {log}')
        finally:
            if process.poll() is None:
                try:
                    command('quit')
                    process.wait(timeout=5)
                except (OSError, TimeoutError, subprocess.TimeoutExpired):
                    process.kill()
                    process.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path, help='driver-enabled AssetVault executable')
    parser.add_argument('--files', type=int, default=1200)
    parser.add_argument('--runs', type=int, default=5)
    parser.add_argument('--evidence', type=Path, help='copy the last screen and logs here')
    args = parser.parse_args()
    if sys.platform != 'darwin' or args.files < 1 or args.runs < 1:
        parser.error('macOS, at least one JPEG and at least one timed launch are required')
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='assetvault-startup-', dir='/tmp') as temp:
        scratch = Path(temp)
        home = scratch / 'home'
        folder = home / 'Pictures'
        folder.mkdir(parents=True)
        original = folder / 'image-000000.jpg'
        Image.new('RGB', (320, 240), (218, 35, 107)).save(original)
        for index in range(1, args.files):
            shutil.copyfile(original, folder / f'image-{index:06}.jpg')
        image = scratch / 'first-photo.png'
        try:
            initial = run(binary, home, scratch / 'warmup.log', image, warmup=True)
            print(f'Warmup: {initial[1]:.3f} s to first image', flush=True)
            samples = []
            for index in range(args.runs):
                window, photo = run(binary, home, scratch / f'run-{index + 1}.log', image)
                samples.append(photo)
                print(f'{index + 1}: window {window:.3f} s, first image {photo:.3f} s', flush=True)
            print(f'Warm first image: median {statistics.median(samples):.3f} s; max {max(samples):.3f} s')
        finally:
            if args.evidence:
                args.evidence.mkdir(parents=True, exist_ok=True)
                for path in [image, *scratch.glob('*.log')]:
                    if path.exists():
                        shutil.copyfile(path, args.evidence / path.name)


if __name__ == '__main__':
    main()
