"""Exercise the actual build entry point without a network or toolchain."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().with_name('build-playback.sh')


class Offline(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.sources = self.root / 'packet sources'
        self.sources.mkdir()
        self.first = self.sources / 'ffmpeg-9.1.tar.xz'
        for name in ('curl', 'tar', 'meson'):
            command = self.root / name
            command.write_text('#!/bin/sh\necho "$0" >> "$TRAP_LOG"\nexit 99\n')
            command.chmod(0o700)

    def rejected(self, *args):
        log = self.root / 'unexpected'
        env = dict(os.environ, PATH=f'{self.root}:{os.environ["PATH"]}', TRAP_LOG=str(log))
        result = subprocess.run(['bash', SCRIPT, 'work', *args], cwd=self.root, env=env,
                                capture_output=True, text=True, timeout=10)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(log.exists(), 'download, extraction or build attempted')
        return result.stderr

    def test_missing_source_never_falls_back(self):
        self.assertIn('Missing or redirected', self.rejected('--offline', self.sources.name))

    def test_bad_hash_before_unpacking(self):
        self.first.write_bytes(b'not FFmpeg')
        self.assertIn('Bad digest', self.rejected('--offline', self.sources.name))
        self.assertEqual(self.first.read_bytes(), b'not FFmpeg')

    def test_linked_archive(self):
        self.first.symlink_to(SCRIPT)
        self.assertIn('Missing or redirected', self.rejected('--offline', self.sources))

    def test_invalid_arguments_do_not_create_work(self):
        for args in [('--offline',), ('--offline', ''), ('--offline', 'absent'),
                     ('--offline', self.sources, '--windows'), ('--other',)]:
            self.assertIn('usage:', self.rejected(*args))
            self.assertFalse((self.root / 'work').exists())

    def test_existing_work_directory(self):
        work = self.root / 'work'
        work.mkdir()
        self.rejected('--offline', self.sources)
        self.assertEqual(list(work.iterdir()), [])


if __name__ == '__main__':
    unittest.main()
