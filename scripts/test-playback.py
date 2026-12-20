"""Exercise a trusted scratch libmpv over loopback HTTPS, without changing system trust.

Usage: python3 scripts/test-playback.py /absolute/path/to/libmpv.dylib
Requires openssl and a development ffmpeg with libx264 and AAC encoders.
"""
import argparse
import ctypes as c
import http.server
import os
import ssl
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


def fixtures(work):
    def run(*args):
        # The host encoder must not load the decoder-only FFmpeg being tested.
        env = os.environ.copy()
        for key in ('LD_LIBRARY_PATH', 'DYLD_LIBRARY_PATH'):
            env.pop(key, None)
        try:
            subprocess.run(args, cwd=work, env=env, check=True, capture_output=True)
        except subprocess.CalledProcessError as exc:
            raise RuntimeError(exc.stderr.decode(errors='replace')) from exc

    run('ffmpeg', '-loglevel', 'error', '-f', 'lavfi', '-i', 'color=red:s=48x64:r=15',
        '-f', 'lavfi', '-i', 'anullsrc=r=48000:cl=stereo', '-t', '8', '-c:v', 'libx264',
        '-threads', '1', '-c:a', 'aac', '-movflags', '+faststart', 'clip.mp4')
    run('openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
        '-subj', '/CN=Local Playback Test', '-keyout', 'ca.key', '-out', 'ca.pem',
        '-addext', 'basicConstraints=critical,CA:TRUE')
    run('openssl', 'req', '-new', '-newkey', 'rsa:2048', '-nodes', '-subj', '/CN=localhost',
        '-keyout', 'key.pem', '-out', 'server.csr')
    (work / 'extensions').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n')
    run('openssl', 'x509', '-req', '-in', 'server.csr', '-CA', 'ca.pem', '-CAkey', 'ca.key',
        '-CAcreateserial', '-days', '1', '-extfile', 'extensions', '-out', 'server.pem')


def probe(lib, url, ca, expected, audio):
    handle = lib.mpv_create()
    if not handle:
        raise RuntimeError('mpv_create failed')

    def prop(name):
        value = lib.mpv_get_property_string(handle, name.encode())
        if not value:
            return ''
        try:
            return c.string_at(value).decode()
        finally:
            lib.mpv_free(value)

    try:
        options = {'config': 'no', 'vo': 'null', 'ao': audio, 'hwdec': 'no', 'keep-open': 'yes',
                   'network-timeout': '3', 'tls-verify': 'yes'}
        if ca:
            options['tls-ca-file'] = str(ca)
            if sys.platform == 'darwin':
                # Secure Transport opens the test CA through FFmpeg's file
                # protocol. Only for this synthetic loopback test, never the app.
                protocols = 'https,tls,tcp,file'
                options['stream-lavf-o'] = f'protocol_whitelist=%{len(protocols)}%{protocols}'
        for key, value in options.items():
            if lib.mpv_set_option_string(handle, key.encode(), value.encode()) < 0:
                raise RuntimeError(f'Unsupported option {key}')
        if lib.mpv_initialize(handle) < 0:
            raise RuntimeError('mpv_initialize failed')
        args = (c.c_char_p * 3)(b'loadfile', url.encode(), None)
        if lib.mpv_command(handle, args) < 0:
            raise RuntimeError('loadfile rejected')
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            event = lib.mpv_wait_event(handle, 0.05).contents
            if event.id == 7 and event.data and event.data[0] == 4 and event.data[1] < 0:
                if expected:
                    raise RuntimeError(f'Unexpected load error {event.data[1]}')
                return
            if prop('audio-params/samplerate') == '48000' and prop('dwidth') == '48':
                if not expected:
                    raise RuntimeError('Invalid TLS connection accepted')
                if float(prop('time-pos') or '0') > 0.35 and prop('current-ao') == audio:
                    return
        raise TimeoutError('No conclusive playback outcome')
    finally:
        lib.mpv_terminate_destroy(handle)


class Event(c.Structure):
    # mpv_event; the first two fields of mpv_event_end_file are reason and error.
    _fields_ = [('id', c.c_int), ('error', c.c_int), ('userdata', c.c_uint64),
                ('data', c.POINTER(c.c_int))]


def main(work, library, audio):
    lib = c.CDLL(str(library.resolve(strict=True)))
    ptr, string = c.c_void_p, c.c_char_p
    for name, result, args in [
        ('create', ptr, []), ('initialize', c.c_int, [ptr]), ('terminate_destroy', None, [ptr]),
        ('set_option_string', c.c_int, [ptr, string, string]), ('free', None, [ptr]),
        ('get_property_string', ptr, [ptr, string]), ('command', c.c_int, [ptr, c.POINTER(string)]),
        ('wait_event', c.POINTER(Event), [ptr, c.c_double]),
    ]:
        fn = getattr(lib, 'mpv_' + name)
        fn.restype, fn.argtypes = result, args
    fixtures(work)
    clip = (work / 'clip.mp4').read_bytes()
    requests = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            requests.append(self.path)
            if self.path == '/redirect':
                self.send_response(302)
                self.send_header('Location', '/clip.mp4')
                self.end_headers()
            elif self.path == '/clip.mp4':
                self.send_response(200)
                self.send_header('Content-Type', 'video/mp4')
                self.send_header('Content-Length', str(len(clip)))
                self.end_headers()
                self.wfile.write(clip)
            else:
                self.send_error(404)

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(work / 'server.pem', work / 'key.pem')
    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
        server.socket = ctx.wrap_socket(server.socket, server_side=True)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            port = server.server_port
            ca = work / 'ca.pem'
            for host, path, trust, expected in [('localhost', '/clip.mp4', None, False),
                                                ('127.0.0.1', '/clip.mp4', ca, False),
                                                ('localhost', '/clip.mp4', ca, True),
                                                ('localhost', '/redirect', ca, True)]:
                requests.clear()
                probe(lib, f'https://{host}:{port}{path}', trust, expected, audio)
                if not expected and requests:
                    raise RuntimeError('Request reached HTTP handler despite TLS error')
                if expected and (path not in requests or '/clip.mp4' not in requests):
                    raise RuntimeError('Missing loopback request')
                print('PASS', audio, host, path, 'test CA' if trust else 'default CA',
                      'played' if expected else 'rejected')
        finally:
            server.shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('library', type=Path)
    parser.add_argument('--audio', choices=['null', 'coreaudio'], default='null')
    args = parser.parse_args()
    for key in list(os.environ):
        if key.lower() in ('http_proxy', 'https_proxy', 'all_proxy'):
            del os.environ[key]
    os.environ['no_proxy'] = 'localhost,127.0.0.1'
    with tempfile.TemporaryDirectory() as directory:
        main(Path(directory), args.library, args.audio)
