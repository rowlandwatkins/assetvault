import argparse
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import urllib.parse

MEDIA = Path('/tmp/av-mock-media')
DATA = json.loads(Path('/tmp/av-mock-data.json').read_text())
models = DATA['models']
images = DATA['images']
TAGS = {1: 'synthetic', 2: 'portrait', 3: 'CC0', 4: 'space', 5: 'original-art', 6: 'ringed', 7: 'blue'}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        with open('/tmp/av-mock-server.log', 'a') as log:
            log.write((fmt % args) + '\n')

    def send_bytes(self, data, content_type):
        self.send_response(200)
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(data)))
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        self.wfile.write(data)

    def send_json(self, value):
        self.send_bytes(json.dumps(value, separators=(',', ':')).encode(), 'application/json')

    def do_GET(self):
        parsed = urllib.parse.urlsplit(self.path)
        path = parsed.path
        query = urllib.parse.parse_qs(parsed.query)
        if path.startswith('/media/'):
            filename = os.path.basename(path)
            file_path = MEDIA / filename
            if not file_path.is_file():
                self.send_error(404)
                return
            content_type = 'image/png' if file_path.suffix.lower() == '.png' else 'application/octet-stream'
            self.send_bytes(file_path.read_bytes(), content_type)
            return
        if path == '/api/v1/enums':
            self.send_json({'BaseModel': ['SDXL 1.0', 'Pony', 'Anima', 'Original Render'], 'ModelType': ['Checkpoint', 'LORA', 'TextualInversion'], 'BaseModelType': ['Standard']})
            return
        if path == '/api/trpc/tag.getVotableTags':
            raw = query.get('input', ['{}'])[0]
            try:
                image_id = json.loads(raw)['json']['id']
            except Exception:
                image_id = None
            tag_ids = set()
            for image in images:
                if image_id is None or image['id'] == image_id:
                    tag_ids.update(image['tagIds'])
            self.send_json({'result': {'data': {'json': [{'id': tag_id, 'name': TAGS[tag_id], 'nsfwLevel': 0} for tag_id in sorted(tag_ids)]}}})
            return
        if path == '/api/v1/models':
            selected = models
            text = query.get('query', [''])[0].lower()
            if text:
                selected = [m for m in selected if text in (m['name'] + ' ' + m['creator']['username'] + ' ' + m['description']).lower()]
            bases = set(query.get('baseModels', []))
            if bases:
                selected = [m for m in selected if bases.intersection(m['baseModels'])]
            types = set(query.get('types', []))
            if types:
                selected = [m for m in selected if m['type'] in types]
            self.send_json({'items': selected, 'metadata': {'nextCursor': None, 'nextPage': None}})
            return
        if path == '/api/v1/images':
            if query.get('type', ['image'])[0] == 'video':
                self.send_json({'items': [], 'metadata': {'nextCursor': None, 'nextPage': None}})
                return
            selected = images
            username = query.get('username', [''])[0]
            if username:
                selected = [image for image in selected if image['username'] == username]
            tags = {int(value) for value in query.get('tags', []) if value.isdigit()}
            if tags:
                selected = [image for image in selected if tags.intersection(image['tagIds'])]
            text = query.get('query', [''])[0].lower()
            if text:
                selected = [image for image in selected if text in (image['username'] + ' ' + image['meta']['prompt']).lower()]
            if 'imageId' in query:
                image_id = int(query['imageId'][0])
                selected = [image for image in selected if image['id'] == image_id]
            self.send_json({'items': selected, 'metadata': {'nextCursor': None, 'nextPage': None}})
            return
        if path.startswith('/api/download/models/'):
            self.send_error(404, 'Fictional model file; downloads are intentionally not provided')
            return
        self.send_error(404)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--port', type=int, default=8765)
    args = parser.parse_args()
    server = ThreadingHTTPServer(('127.0.0.1', args.port), Handler)
    print(f'Mock catalogue on http://127.0.0.1:{args.port} with {len(models)} models and {len(images)} images')
    server.serve_forever()
