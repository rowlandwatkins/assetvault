from PIL import Image, ImageDraw, ImageFont
import math, io, os, zipfile, struct

try:
    FONT_B = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 56)
    FONT_M = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 40)
    FONT_S = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 28)
except Exception:
    FONT_B = FONT_M = FONT_S = ImageFont.load_default()

W, H = 1200, 800

def lerp(a, b, t):
    return tuple(int(a[i] * (1 - t) + b[i] * t) for i in range(3))

def vgrad(w, h, top, bottom):
    im = Image.new("RGB", (w, h))
    px = im.load()
    for y in range(h):
        c = lerp(top, bottom, y / max(1, h - 1))
        for x in range(w):
            px[x, y] = c
    return im

def scene(path, top, bottom, sun, sun_pos, hills, label=None, sub=None, fmt="JPEG", size=(W, H), **save_kw):
    w, h = size
    im = vgrad(w, h, top, bottom)
    d = ImageDraw.Draw(im)
    sx, sy = sun_pos
    r = min(w, h) / 9
    for k in range(6, 0, -1):
        rr = r * (1 + k * 0.35)
        d.ellipse([sx - rr, sy - rr, sx + rr, sy + rr], fill=lerp(sun, top, min(1, k * 0.14)))
    d.ellipse([sx - r, sy - r, sx + r, sy + r], fill=sun)
    for idx, (col, base, amp, n) in enumerate(hills):
        pts = [(0, h)]
        for i in range(n + 1):
            x = w * i / n
            y = base * h + math.sin(i * 1.7 + idx) * amp * h + math.sin(i * 3.1 + idx * 2) * amp * h * 0.5
            pts.append((x, y))
        pts.append((w, h))
        d.polygon(pts, fill=col)
    if label:
        d.text((60, 52), label, fill=(255, 255, 255), font=FONT_B)
    if sub:
        d.text((60, 128), sub, fill=(240, 245, 255), font=FONT_S)
    im.save(path, fmt, **save_kw)
    return im

# --- fun landmark drawings ---
def draw_london(im):
    d = ImageDraw.Draw(im)
    w, h = im.size
    d.rectangle([0, h * 0.72, w, h], fill=(34, 48, 74))
    # Big Ben
    bx = 700
    d.rectangle([bx, 250, bx + 70, 580], fill=(52, 64, 92))
    d.polygon([(bx - 10, 250), (bx + 35, 150), (bx + 80, 250)], fill=(60, 74, 106))
    d.ellipse([bx + 14, 200, bx + 56, 242], fill=(255, 235, 180))
    # London Eye
    ex, ey, er = 360, 400, 190
    d.ellipse([ex - er, ey - er, ex + er, ey + er], outline=(230, 235, 245), width=6)
    for k in range(16):
        a = math.tau * k / 16
        x, y = ex + er * math.cos(a), ey + er * math.sin(a)
        d.line([ex, ey, x, y], fill=(200, 208, 225), width=2)
        d.ellipse([x - 12, y - 12, x + 12, y + 12], fill=(210, 220, 235))
    d.line([ex, ey, ex - 80, 580], fill=(190, 200, 220), width=8)
    d.line([ex, ey, ex + 80, 580], fill=(190, 200, 220), width=8)

def draw_sydney(im):
    d = ImageDraw.Draw(im)
    w, h = im.size
    d.rectangle([0, h * 0.68, w, h], fill=(18, 60, 98))
    # Opera house shells
    for k, (x, s) in enumerate([(180, 1.0), (330, 1.25), (500, 1.4), (690, 1.25), (850, 1.0)]):
        bw = 190 * s
        d.pieslice([x, 540 - 300 * s, x + bw, 540 + 120 * s], 200, 340, fill=(244, 240, 228))
        d.pieslice([x + 20, 540 - 240 * s, x + bw - 20, 540 + 100 * s], 200, 340, fill=(228, 224, 210))
    d.rectangle([0, 540, w, 560], fill=(240, 240, 230))
    # Bridge arch
    d.arc([760, 350, 1300, 720], 200, 340, fill=(70, 78, 96), width=24)

def draw_sf(im):
    d = ImageDraw.Draw(im)
    w, h = im.size
    d.rectangle([0, h * 0.66, w, h], fill=(24, 62, 92))
    col = (204, 64, 54)
    for tx in (360, 840):
        d.rectangle([tx - 22, 220, tx + 22, 560], fill=col)
        d.rectangle([tx - 44, 300, tx + 44, 324], fill=col)
        d.rectangle([tx - 40, 380, tx + 40, 400], fill=col)
    d.rectangle([140, 300, 1060, 316], fill=col)
    for k in range(1, 8):
        t = k / 8
        x = 360 + (840 - 360) * (k / 8)
        d.line([360, 316, 840, 316], fill=col, width=4)
        d.arc([360 - 220 * (1 - k / 8), 316, 360 + 220 * k / 8, 340], 180, 360, fill=col, width=2)
    for x in (360, 840):
        for s in (-1, 1):
            d.line([x, 300, x + s * 220, 560], fill=col, width=4)

def draw_paris(im):
    d = ImageDraw.Draw(im)
    w, h = im.size
    d.rectangle([0, h * 0.72, w, h], fill=(38, 44, 70))
    cx = 600
    # tower legs
    d.polygon([(cx - 20, 200), (cx + 20, 200), (cx + 150, 600), (cx + 80, 600)], fill=(58, 60, 84))
    d.polygon([(cx + 20, 200), (cx - 20, 200), (cx - 150, 600), (cx - 80, 600)], fill=(58, 60, 84))
    d.rectangle([cx - 34, 200, cx + 34, 226], fill=(58, 60, 84))
    d.rectangle([cx - 50, 330, cx + 50, 346], fill=(58, 60, 84))
    d.rectangle([cx - 130, 470, cx + 130, 486], fill=(58, 60, 84))
    d.arc([cx - 90, 520, cx + 90, 660], 180, 360, fill=(58, 60, 84), width=14)
    d.polygon([(cx - 10, 200), (cx, 150), (cx + 10, 200)], fill=(58, 60, 84))

# 01-04 geotagged
im = scene("01-london.jpg", (58, 96, 160), (120, 160, 200), (255, 230, 170), (930, 190),
           [((52, 74, 100), 0.86, 0.02, 3)], "London, UK", "51.50740, -0.12780  ·  synthetic sample")
draw_london(im); im.save("01-london.jpg", "JPEG", quality=88)
im = scene("02-sydney.jpg", (44, 92, 150), (150, 190, 215), (255, 220, 150), (980, 180),
           [((26, 80, 110), 0.80, 0.015, 3)], "Sydney, Australia", "33.85680 S, 151.21530 E  ·  synthetic sample")
draw_sydney(im); im.save("02-sydney.jpg", "JPEG", quality=88)
im = scene("03-san-francisco.jpg", (228, 130, 90), (250, 190, 130), (255, 240, 200), (900, 210),
           [((90, 80, 90), 0.82, 0.02, 3)], "San Francisco, USA", "37.81990 N, 122.47830 W  ·  synthetic sample")
draw_sf(im); im.save("03-san-francisco.jpg", "JPEG", quality=88)
im = scene("04-paris.jpg", (86, 96, 150), (190, 170, 190), (255, 235, 200), (300, 200),
           [((66, 70, 100), 0.86, 0.015, 3)], "Paris, France", "48.85667 N, 2.29333 E  ·  XMP location sample")
draw_paris(im); im.save("04-paris.jpg", "JPEG", quality=88)

# 05 AI-generated (abstract) + markers
im = scene("05-ai-generated.jpg", (30, 20, 60), (110, 40, 120), (255, 120, 200), (600, 300),
           [((50, 30, 90), 0.75, 0.05, 5), ((90, 40, 130), 0.88, 0.04, 6)],
           "Synthetic AI Sample", "generated texture  ·  AI detection sample")
with open("05-ai-generated.jpg", "ab") as f:
    f.write(b"\nAI-generated\nStable Diffusion\nNegative prompt:\nSteps: 30\n")

# 06 camera EXIF jpg
im = scene("06-camera-exif.jpg", (40, 70, 120), (220, 180, 140), (255, 225, 160), (850, 220),
           [((40, 60, 90), 0.80, 0.03, 4), ((60, 90, 100), 0.90, 0.02, 5)],
           "Camera EXIF Sample", "Rich EXIF metadata (camera, exposure, time)")
exif = Image.Exif()
exif[0x010F] = "AssetVault"                       # Make
exif[0x0110] = "Sample Camera X1"               # Model
exif[0x0131] = "AssetVault Sample Generator"      # Software
exif[0x0132] = "2026:12:16 10:00:00"            # DateTime
exif[0x0112] = 1                                # Orientation
exif[0x8769] = {                                # Exif IFD
    0x829A: (1, 125),                           # ExposureTime
    0x829D: (28, 10),                           # FNumber
    0x8827: 100,                                # ISOSpeedRatings
    0x9003: "2026:12:16 10:00:00",              # DateTimeOriginal
    0x9004: "2026:12:16 10:00:00",              # DateTimeDigitized
    0x920A: (50, 1),                            # FocalLength
    0xA002: (1200, 1),                          # PixelXDimension
    0xA003: (800, 1),                           # PixelYDimension
}
im.save("06-camera-exif.jpg", "JPEG", quality=88, exif=exif)

# 07 transparent PNG logo
im = Image.new("RGBA", (1000, 800), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
d.rounded_rectangle([120, 120, 880, 680], radius=120, fill=(38, 86, 150, 255))
d.ellipse([330, 190, 670, 530], fill=(230, 240, 252, 255))
d.ellipse([410, 270, 590, 450], fill=(38, 86, 150, 255))
d.polygon([(420, 610), (500, 470), (560, 550), (600, 500), (660, 610)], fill=(110, 200, 150, 255))
d.text((170, 690), "transparent PNG (RGBA)", fill=(60, 60, 70, 255), font=FONT_S)
im.save("07-transparent-logo.png", "PNG")

# 08 screenshot-style PNG with text chunks
im = Image.new("RGB", (1200, 800), (246, 247, 250))
d = ImageDraw.Draw(im)
d.rectangle([0, 0, 1200, 70], fill=(28, 36, 52))
d.text((24, 16), "Sample Dashboard", fill=(255, 255, 255), font=FONT_M)
d.rectangle([0, 70, 170, 800], fill=(232, 235, 242))
for k in range(5):
    d.rounded_rectangle([20, 100 + k * 56, 150, 136 + k * 56], radius=10, fill=(200, 208, 222))
for k in range(3):
    for j in range(2):
        x, y = 200 + j * 480, 110 + k * 210
        d.rounded_rectangle([x, y, x + 450, y + 180], radius=16, fill=(255, 255, 255), outline=(214, 219, 230), width=2)
        d.rectangle([x + 24, y + 26, x + 220, y + 44], fill=(60, 74, 100))
        d.rectangle([x + 24, y + 70, x + 400, y + 140], fill=(210, 222, 240))
from PIL import PngImagePlugin
meta = PngImagePlugin.PngInfo()
meta.add_text("Title", "Sample Dashboard Screenshot")
meta.add_text("Author", "AssetVault Sample Generator")
meta.add_text("Software", "Pillow")
im.save("08-screenshot.png", "PNG", pnginfo=meta)

# 09 animated GIF
frames = []
for k in range(8):
    fr = vgrad(600, 400, (30, 60, 110), (150, 190, 220))
    dr = ImageDraw.Draw(fr)
    t = k / 8
    x = 100 + 400 * t
    y = 300 - abs(math.sin(t * math.pi)) * 180
    dr.ellipse([x - 40, y - 40, x + 40, y + 40], fill=(255, 200, 90))
    dr.rectangle([0, 340, 600, 400], fill=(30, 50, 80))
    dr.text((20, 20), "Animated GIF", fill=(255, 255, 255), font=FONT_M)
    frames.append(fr)
frames[0].save("09-animation.gif", save_all=True, append_images=frames[1:], duration=120, loop=0)

# 10 WebP
im = scene("10-web-photo.webp", (60, 110, 160), (180, 210, 225), (255, 235, 180), (820, 200),
           [((40, 90, 110), 0.82, 0.03, 4), ((30, 70, 90), 0.92, 0.015, 5)],
           "WebP Sample", "Lake and mountains  ·  WebP format", fmt="WEBP", quality=86)

# 11 HEIC source (converted to HEIC on the Mac with sips)
im = scene("11-heic-src.jpg", (70, 120, 170), (210, 220, 235), (255, 226, 170), (320, 190),
           [((46, 84, 110), 0.80, 0.025, 4), ((36, 66, 92), 0.92, 0.015, 5)],
           "HEIC Sample", "iPhone-style photo  ·  HEIC/HEIF format")
im.save("11-heic-src.jpg", "JPEG", quality=90)

# 12 AVIF source
im = scene("12-avif-src.jpg", (120, 80, 140), (240, 190, 170), (255, 240, 200), (880, 220),
           [((80, 60, 110), 0.82, 0.03, 4), ((54, 44, 84), 0.92, 0.02, 5)],
           "AVIF Sample", "Next-gen image format  ·  AVIF")
im.save("12-avif-src.jpg", "JPEG", quality=90)

# 13 BMP
scene("13-bitmap.bmp", (150, 90, 60), (240, 200, 140), (255, 245, 210), (900, 180),
      [((110, 70, 60), 0.80, 0.03, 4), ((70, 50, 50), 0.92, 0.02, 5)],
      "BMP Sample", "Uncompressed bitmap", fmt="BMP")

# 14 TIFF document scan
im = Image.new("RGB", (900, 1200), (250, 248, 240))
d = ImageDraw.Draw(im)
d.rectangle([70, 70, 830, 1130], outline=(200, 196, 186), width=4)
d.text((110, 110), "INVOICE / DOCUMENT SCAN", fill=(50, 50, 60), font=FONT_M)
y = 200
for k in range(18):
    d.rectangle([110, y, 110 + 600 - (k % 4) * 90, y + 14], fill=(120, 118, 112))
    y += 46
d.text((110, 1070), "TIFF sample  ·  scan simulation", fill=(110, 108, 100), font=FONT_S)
im.save("14-scan.tiff", "TIFF", compression="tiff_deflate")

# 15 panorama
scene("15-panorama.jpg", (40, 60, 110), (200, 150, 120), (255, 210, 150), (1400, 170),
      [((50, 70, 100), 0.72, 0.03, 6), ((40, 56, 80), 0.86, 0.02, 7), ((28, 40, 60), 0.96, 0.015, 8)],
      "Panorama 1800 × 600", "Wide-format JPEG sample", size=(1800, 600))

# 16 grayscale JPEG
im = scene("16-grayscale.jpg", (60, 60, 60), (190, 190, 190), (240, 240, 240), (600, 190),
           [((40, 40, 40), 0.78, 0.03, 5), ((24, 24, 24), 0.9, 0.02, 6)],
           "Grayscale Sample", "Single-channel JPEG").convert("L")
im.save("16-grayscale.jpg", "JPEG", quality=88)

# 17 torus STL (binary)
def write_stl(path, tris):
    with open(path, "wb") as f:
        f.write(b"AssetVault torus sample".ljust(80, b"\0"))
        f.write(struct.pack("<I", len(tris)))
        for a, b, c in tris:
            f.write(struct.pack("<3f", 0, 0, 0))
            for v in (a, b, c):
                f.write(struct.pack("<3f", *v))
            f.write(struct.pack("<H", 0))

R, r = 1.0, 0.38
nu, nv = 40, 20
def torus_pt(u, v):
    x = (R + r * math.cos(v)) * math.cos(u)
    y = (R + r * math.cos(v)) * math.sin(u)
    z = r * math.sin(v)
    return (x, y, z)
tris = []
for i in range(nu):
    for j in range(nv):
        u0, u1 = math.tau * i / nu, math.tau * (i + 1) / nu
        v0, v1 = math.tau * j / nv, math.tau * (j + 1) / nv
        p00, p10, p11, p01 = torus_pt(u0, v0), torus_pt(u1, v0), torus_pt(u1, v1), torus_pt(u0, v1)
        tris.append((p00, p10, p11))
        tris.append((p00, p11, p01))
write_stl("17-torus.stl", tris)

# 18 cube OBJ
with open("18-cube.obj", "w") as f:
    f.write("# AssetVault cube sample\n")
    verts = [(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)]
    for x,y,z in verts:
        f.write(f"v {x} {y} {z}\n")
    normals = [(0,0,-1),(0,0,1),(0,-1,0),(0,1,0),(-1,0,0),(1,0,0)]
    for x,y,z in normals:
        f.write(f"vn {x} {y} {z}\n")
    faces = [(1,4,3,2,1),(5,6,7,8,2),(1,2,6,5,3),(3,4,8,7,4),(1,5,8,4,5),(2,3,7,6,6)]
    for a,b,c,d,n in faces:
        f.write(f"f {a}//{n} {b}//{n} {c}//{n} {d}//{n}\n")

# 19 pyramid 3MF
import zipfile
verts = [(-1,-1,0),(1,-1,0),(1,1,0),(-1,1,0),(0,0,1.6)]
faces = [(0,2,1),(0,3,2),(0,1,4),(1,2,4),(2,3,4),(3,0,4)]
xml_v = "\n".join(f'          <vertex x="{x}" y="{y}" z="{z}" />' for x,y,z in verts)
xml_t = "\n".join(f'          <triangle v1="{a}" v2="{b}" v3="{c}" />' for a,b,c in faces)
model = f'''<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model">
      <mesh>
        <vertices>
{xml_v}
        </vertices>
        <triangles>
{xml_t}
        </triangles>
      </mesh>
    </object>
  </resources>
  <build><item objectid="1" /></build>
</model>
'''
with zipfile.ZipFile("19-pyramid.3mf", "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>')
    z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" /></Relationships>')
    z.writestr("3D/3dmodel.model", model)

# 20 hero PNG (starry night lake)
im = vgrad(1200, 800, (12, 18, 46), (60, 60, 110))
d = ImageDraw.Draw(im)
import random
random.seed(7)
for _ in range(160):
    x, y = random.randint(0, 1199), random.randint(0, 430)
    r = random.choice([1, 1, 1, 2])
    d.ellipse([x - r, y - r, x + r, y + r], fill=(235, 238, 255))
d.ellipse([760, 120, 920, 280], fill=(250, 244, 210))
d.ellipse([790, 105, 950, 265], fill=(16, 22, 52))
d.polygon([(0, 560), (220, 330), (400, 500), (560, 380), (760, 560)], fill=(24, 30, 58))
d.polygon([(0, 620), (280, 480), (520, 610), (820, 460), (1200, 640), (1200, 800), (0, 800)], fill=(14, 20, 40))
d.polygon([(0, 640), (300, 650), (600, 640), (900, 660), (1200, 650), (1200, 800), (0, 800)], fill=(24, 44, 82))
for k in range(26):
    y = 660 + k * 5
    wl = 60 + (k % 5) * 40
    x = (k * 137) % 1150
    d.line([x, y, x + wl, y], fill=(90, 120, 180), width=2)
d.text((60, 60), "Night Sky over the Lake", fill=(240, 244, 255), font=FONT_B)
im.save("20-hero.png", "PNG")

# add EXIF GPS to 01-03 and XMP to 04 using PIL Exif
def gps_exif(lat, lon, alt):
    exif = Image.Exif()
    def dms(v):
        v = abs(v); deg = int(v); m = int((v - deg) * 60); s = int(round(((v - deg) * 60 - m) * 60))
        return (deg, m, s)
    exif[0x8825] = {
        1: 'N' if lat >= 0 else 'S', 2: dms(lat),
        3: 'E' if lon >= 0 else 'W', 4: dms(lon),
        5: 0 if alt >= 0 else 1, 6: float(alt),
    }
    return exif

for name, lat, lon, alt in [("01-london.jpg", 51.5074, -0.1278, 12), ("02-sydney.jpg", -33.8568, 151.2153, 4), ("03-san-francisco.jpg", 37.8199, -122.4783, 67)]:
    im = Image.open(name).convert("RGB")
    im.save(name, "JPEG", quality=88, exif=gps_exif(lat, lon, alt))

# XMP for 04-paris.jpg (no EXIF block; APP1 XMP segment)
im = Image.open("04-paris.jpg").convert("RGB")
buf = io.BytesIO(); im.save(buf, "JPEG", quality=88); jpeg = buf.getvalue()
xmp = '''<?xpacket begin="\ufeff" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="48,51.4N" exif:GPSLongitude="2,17.6E"/>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>'''
payload = b"http://ns.adobe.com/xap/1.0/\x00" + xmp.encode("utf-8")
seg = b"\xff\xe1" + (len(payload) + 2).to_bytes(2, "big") + payload
open("04-paris.jpg", "wb").write(jpeg[:2] + seg + jpeg[2:])

os.remove("11-heic-src.jpg"); os.remove("12-avif-src.jpg")
print(sorted(os.listdir(".")))
