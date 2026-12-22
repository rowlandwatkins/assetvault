import argparse
import hashlib
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from PIL import Image, ImageOps, ImageEnhance
import urllib.parse

MEDIA = Path('/tmp/av-mock-media')
MEDIA.mkdir(parents=True, exist_ok=True)

# Original derivatives of the CC0 MPFB output; no external image inputs.
source = Image.open(MEDIA / 'person-1.png').convert('RGB')
derivatives = [
    ('person-1-alt1.png', ImageOps.mirror(source), 'horizontal mirror'),
    ('person-1-alt2.png', source.crop((32, 32, 608, 608)), 'center crop'),
    ('person-1-alt3.png', ImageEnhance.Color(source).enhance(0.65), 'reduced colour saturation'),
]
for filename, image, operation in derivatives:
    image.save(MEDIA / filename, optimize=True)
for index in range(2, 9):
    image = Image.open(MEDIA / f'person-{index}.png').convert('RGB')
    filename = f'person-{index}-alt.png'
    ImageOps.mirror(image).save(MEDIA / filename, optimize=True)
    derivatives.append((filename, None, 'horizontal mirror'))
for index in range(1, 9):
    image = Image.open(MEDIA / f'space-{index}.png').convert('RGB')
    filename = f'space-{index}-alt.png'
    ImageOps.mirror(image).save(MEDIA / filename, optimize=True)
    derivatives.append((filename, None, 'horizontal mirror'))

people = [
    ('Avery', 'avery_lab', 'Avery Portrait Series', 'person-1.png'),
    ('Blake', 'blake_lab', 'Blake Portrait Series', 'person-2.png'),
    ('Casey', 'casey_lab', 'Casey Portrait Series', 'person-3.png'),
    ('Devon', 'devon_lab', 'Devon Workwear Portraits', 'person-4.png'),
    ('Emery', 'emery_lab', 'Emery Elegance Portraits', 'person-5.png'),
    ('Finley', 'finley_lab', 'Finley Classic Portraits', 'person-6.png'),
    ('Gray', 'gray_lab', 'Gray Studio Portraits', 'person-7.png'),
    ('Harper', 'harper_lab', 'Harper Casual Portraits', 'person-8.png'),
]
space = [
    ('Orbital Dreams', 'space-1.png'),
    ('Nebula Studies', 'space-2.png'),
    ('Ringed Worlds', 'space-3.png'),
    ('Starlight Atlas', 'space-4.png'),
    ('Distant Suns', 'space-5.png'),
    ('Planetary Portraits', 'space-6.png'),
    ('Celestial Cartography', 'space-7.png'),
    ('Outer Orbits', 'space-8.png'),
]
TAGS = {
    1: 'synthetic',
    2: 'portrait',
    3: 'CC0',
    4: 'space',
    5: 'original-art',
    6: 'ringed',
    7: 'blue',
}

models = []
images = []
for index, (name, username, title, filename) in enumerate(people, 1):
    models.append((index, name, username, title, filename, False))
for index, (title, filename) in enumerate(space, 9):
    models.append((index, 'Space Lab', 'space_lab', title, filename, True))

for model_id, creator_name, username, title, filename, is_space in models:
    version_id = 2000 + model_id
    model_images = [filename]
    if model_id == 1:
        model_images += ['person-1-alt1.png', 'person-1-alt2.png', 'person-1-alt3.png']
    elif not is_space:
        model_images.append(f'person-{model_id}-alt.png')
    else:
        model_images.append(f'space-{model_id - 8}-alt.png')
    version_images = []
    for image_index, image_filename in enumerate(model_images, 1):
        image_id = 3000 + model_id * 10 + image_index
        prompt = (
            f'original programmatic {title.lower()} artwork, deep blue nebula and stars, no third-party imagery'
            if is_space else
            f'original synthetic portrait of {creator_name}, soft studio lighting, clothed CC0 render'
        )
        meta = {
            'Size': '900x600' if is_space else '640x640',
            'seed': 123000 + image_id,
            'steps': 30,
            'sampler': 'DPM++ 2M Karras',
            'cfgScale': 6.5,
            'prompt': prompt,
            'negativePrompt': 'real person, third-party artwork, text, watermark',
        }
        if image_index == 1:
            meta['meta'] = dict(meta)
        tag_ids = [1, 4, 5] if is_space else [1, 2, 3]
        if is_space and model_id % 2 == 0:
            tag_ids.append(6)
        if not is_space and model_id % 2 == 1:
            tag_ids.append(7)
        item = {
            'id': image_id,
            'url': f'http://127.0.0.1:8765/media/{image_filename}',
            'hash': hashlib.sha256(f'{title}/{image_filename}'.encode()).hexdigest()[:16],
            'width': 900 if is_space else 640,
            'height': 600 if is_space else 640,
            'nsfwLevel': 'None',
            'type': 'image',
            'nsfw': False,
            'browsingLevel': 1,
            'createdAt': '2026-01-01T00:00:00.000Z',
            'postId': 8000 + image_id,
            'thumbnail': None,
            'stats': {'likeCount': 10 + image_id % 50, 'heartCount': 20 + image_id % 30, 'commentCount': image_id % 5},
            'meta': meta,
            'username': username,
            'baseModel': 'Original Render' if is_space else 'SDXL 1.0',
            'modelVersionIds': [version_id],
            'tagIds': tag_ids,
            'hasMeta': image_index == 1,
        }
        images.append(item)
        version_images.append({
            'id': image_id,
            'url': item['url'],
            'nsfwLevel': 1,
            'width': item['width'],
            'height': item['height'],
            'hash': item['hash'],
            'type': 'image',
            'minor': False,
            'poi': False,
            'hasMeta': item['hasMeta'],
            'hasPositivePrompt': False,
            'onSite': False,
            'remixOfId': None,
            'meta': meta,
        })
    models[model_id - 1] = {
        'id': 1000 + model_id,
        'name': title,
        'coverImageId': version_images[0]['id'],
        'sfwCoverImageId': version_images[0]['id'],
        'description': '<p>Fictional synthetic model for guide capture. Original renders and programmatic art only; no real people or third-party artwork.</p>',
        'allowNoCredit': True,
        'allowCommercialUse': True,
        'allowDerivatives': True,
        'allowDifferentLicense': True,
        'type': 'Checkpoint',
        'minor': False,
        'sfwOnly': True,
        'poi': False,
        'nsfw': False,
        'nsfwLevel': 0,
        'availability': 'Public',
        'userId': 9000 + model_id,
        'hasActivePaidAccess': False,
        'hasSfwFace': True,
        'baseModels': ['Original Render' if is_space else 'SDXL 1.0'],
        'cosmetic': False,
        'eventDecoration': False,
        'supportsGeneration': True,
        'stats': {'downloadCount': 100 * model_id, 'favoriteCount': 10 * model_id, 'commentCount': model_id},
        'creator': {'username': username, 'image': f'http://127.0.0.1:8765/media/{filename}'},
        'tags': ['space', 'original-art'] if is_space else ['synthetic', 'portrait', 'CC0'],
        'modelVersions': [{
            'id': version_id,
            'index': 0,
            'name': 'v1.0',
            'baseModel': 'Original Render' if is_space else 'SDXL 1.0',
            'baseModelType': 'Standard',
            'publishedAt': '2026-01-01T00:00:00.000Z',
            'flags': {},
            'availability': 'Public',
            'nsfwLevel': 0,
            'description': '<p>Original synthetic version for guide capture.</p>',
            'trainedWords': ['synthetic', 'original'],
            'vaeId': None,
            'coveredNext': False,
            'paidAccess': False,
            'stats': {'downloadCount': 100 * model_id, 'ratingCount': model_id, 'rating': 5.0},
            'supportsGeneration': True,
            'files': [{
                'id': 5000 + model_id,
                'sizeKB': 1024.0,
                'name': 'fictional.safetensors',
                'overrideName': None,
                'type': 'Model',
                'pickleScanResult': 'Success',
                'pickleScanMessage': 'No Pickle imports',
                'virusScanResult': 'Success',
                'virusScanMessage': None,
                'scannedAt': '2026-01-01T00:00:00.000Z',
                'metadata': {'format': 'SafeTensor', 'size': 'pruned', 'fp': 'fp16'},
                'hashes': {'SHA256': hashlib.sha256(title.encode()).hexdigest()},
                'downloadUrl': f'/media/fictional-{model_id}.safetensors',
                'primary': True,
            }],
            'images': version_images,
            'downloadUrl': f'/api/download/models/{version_id}',
        }],
        'metadata': {},
    }

# Replace the temporary tuple at each model index with the completed object.
models = [model for model in models if isinstance(model, dict)]
DATA = {'models': models, 'images': images}
with open('/tmp/av-mock-data.json', 'w') as output:
    json.dump(DATA, output, indent=2, sort_keys=True)
    output.write('\n')

provenance = {
    'status': 'fictional metadata and original images only; no Civitai content',
    'people_render_manifest': json.loads(Path('/tmp/av-mpfb/people/manifest.json').read_text()),
    'derivatives': [
        {'file': filename, 'operation': operation, 'sha256': hashlib.sha256((MEDIA / filename).read_bytes()).hexdigest()}
        for filename, _, operation in derivatives if filename in os.listdir(MEDIA)
    ],
    'space_images': [
        {'file': f'space-{index}.png', 'sha256': hashlib.sha256((MEDIA / f'space-{index}.png').read_bytes()).hexdigest(), 'origin': 'original deterministic PIL/numpy artwork'}
        for index in range(1, 9)
    ],
    'note': 'All catalogue names, creators, prompts, tags and model files are fictional. Images are original MPFB/CC0 renders, derivatives, or original programmatic artwork.',
}
with open(MEDIA / 'provenance.json', 'w') as output:
    json.dump(provenance, output, indent=2, sort_keys=True)
    output.write('\n')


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
            self.send_json({
                'BaseModel': ['SDXL 1.0', 'Pony', 'Anima', 'Original Render'],
                'ModelType': ['Checkpoint', 'LORA', 'TextualInversion'],
                'BaseModelType': ['Standard'],
            })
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
            self.send_json({'result': {'data': {'json': [
                {'id': tag_id, 'name': TAGS[tag_id], 'nsfwLevel': 0}
                for tag_id in sorted(tag_ids)
            ]}}})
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
