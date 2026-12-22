from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT = Path('/tmp/av-mock-media')
OUT.mkdir(parents=True, exist_ok=True)
for person in range(1, 9):
    (OUT / f'person-{person}.png').write_bytes(Path(f'/tmp/av-mpfb/people/person-{person}.png').read_bytes())

W, H = 900, 600
for index in range(1, 9):
    rng = np.random.default_rng(7300 + index)
    y = np.linspace(0, 1, H)[:, None]
    x = np.linspace(0, 1, W)[None, :]
    top = np.array([5 + index, 8 + index * 2, 22 + index * 3], dtype=float)
    bottom = np.array([18 + index * 2, 7 + index, 35 + index * 2], dtype=float)
    gradient = top[None, None, :] * (1 - y[:, :, None]) + bottom[None, None, :] * y[:, :, None]
    gradient = np.broadcast_to(gradient, (H, W, 3)).copy()
    base = Image.fromarray(np.uint8(np.clip(gradient, 0, 255)), 'RGB')

    clouds = rng.normal(0, 1, (H // 8, W // 8)).astype(np.float32)
    cloud_img = Image.fromarray(np.uint8(np.clip(clouds * 24 + 128, 0, 255)), 'L')
    cloud_img = cloud_img.resize((W, H), Image.Resampling.BICUBIC).filter(ImageFilter.GaussianBlur(28))
    cloud = np.asarray(cloud_img).astype(float) / 255.0
    tint = np.array([[65 + index * 5, 35 + index * 3, 115 + index * 4],
                     [20 + index * 2, 95 + index * 4, 115 + index * 3]], dtype=float)
    mask = np.clip((cloud - 0.40) * 1.5, 0, 0.55)[:, :, None]
    colored = tint[0][None, None, :] * (1 - x[:, :, None]) + tint[1][None, None, :] * x[:, :, None]
    arr = np.asarray(base).astype(float)
    arr = arr * (1 - mask) + colored * mask
    base = Image.fromarray(np.uint8(np.clip(arr, 0, 255)), 'RGB')

    stars = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    draw = ImageDraw.Draw(stars)
    for _ in range(420):
        sx = int(rng.integers(0, W))
        sy = int(rng.integers(0, H))
        radius = float(rng.choice([0.45, 0.6, 0.8, 1.0, 1.4, 1.8], p=[0.25, 0.25, 0.22, 0.16, 0.08, 0.04]))
        brightness = int(rng.integers(150, 256))
        color = (brightness, brightness, min(255, brightness + int(rng.integers(0, 25))), int(rng.integers(150, 256)))
        draw.ellipse((sx - radius, sy - radius, sx + radius, sy + radius), fill=color)
        if radius > 1.5:
            draw.line((sx - 4, sy, sx + 4, sy), fill=(color[0], color[1], color[2], 110), width=1)
            draw.line((sx, sy - 4, sx, sy + 4), fill=(color[0], color[1], color[2], 110), width=1)
    base = Image.alpha_composite(base.convert('RGBA'), stars)

    planet = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    draw = ImageDraw.Draw(planet)
    radius = int(rng.integers(55, 105))
    cx = int(rng.integers(130, W - 130))
    cy = int(rng.integers(130, H - 130))
    palette = [(92, 145, 190), (170, 110, 75), (115, 135, 160), (145, 105, 145), (85, 155, 145)]
    color = palette[index % len(palette)]
    if index % 2 == 0:
        for ring_radius, alpha in [(radius + 35, 90), (radius + 48, 55)]:
            draw.ellipse((cx - ring_radius * 2, cy - ring_radius // 2, cx + ring_radius * 2, cy + ring_radius // 2), outline=(*color, alpha), width=5)
    for offset in range(radius, 0, -1):
        light = 0.35 + 0.65 * (1 - offset / radius)
        c = tuple(int(v * light) for v in color) + (255,)
        draw.ellipse((cx - offset, cy - offset, cx + offset, cy + offset), fill=c)
    draw.ellipse((cx - radius // 2, cy - radius // 2, cx + radius // 5, cy + radius // 5), fill=(255, 255, 255, 22))
    base = Image.alpha_composite(base, planet)

    moon = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    draw = ImageDraw.Draw(moon)
    mx = int(rng.integers(60, W - 60))
    my = int(rng.integers(60, H - 60))
    mr = int(rng.integers(8, 20))
    draw.ellipse((mx - mr, my - mr, mx + mr, my + mr), fill=(185, 190, 200, 255))
    draw.ellipse((mx - mr // 2, my - mr // 2, mx + mr // 3, my + mr // 3), fill=(225, 225, 225, 40))
    base = Image.alpha_composite(base, moon)
    base.convert('RGB').save(OUT / f'space-{index}.png', optimize=True)
    print('Wrote', OUT / f'space-{index}.png')
