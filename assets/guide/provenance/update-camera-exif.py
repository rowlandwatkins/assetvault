from PIL import Image, ImageDraw, ImageFont, TiffImagePlugin
import math
def vgrad(w, h, top, bottom):
    im = Image.new("RGB", (w, h)); px = im.load()
    for y in range(h):
        t = y / max(1, h - 1)
        c = tuple(int(top[i]*(1-t) + bottom[i]*t) for i in range(3))
        for x in range(w): px[x, y] = c
    return im
try:
    FONT_B = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 56)
    FONT_S = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 28)
except Exception:
    FONT_B = FONT_S = ImageFont.load_default()
W, H = 1200, 800
im = vgrad(W, H, (40, 70, 120), (220, 180, 140))
d = ImageDraw.Draw(im)
sx, sy, r = 850, 220, min(W,H)/9
for k in range(6, 0, -1):
    rr = r*(1+k*0.35)
    c = tuple(int((255,225,160)[i]*(1-min(1,k*0.14)) + (40,70,120)[i]*min(1,k*0.14)) for i in range(3))
    d.ellipse([sx-rr, sy-rr, sx+rr, sy+rr], fill=c)
d.ellipse([sx-r, sy-r, sx+r, sy+r], fill=(255,225,160))
for idx, (col, base, amp, n) in enumerate([((40,60,90), 0.80, 0.03, 4), ((60,90,100), 0.90, 0.02, 5)]):
    pts=[(0,H)]
    for i in range(n+1):
        x = W*i/n
        y = base*H + math.sin(i*1.7+idx)*amp*H + math.sin(i*3.1+idx*2)*amp*H*0.5
        pts.append((x,y))
    pts.append((W,H))
    d.polygon(pts, fill=col)
d.text((60, 52), "Camera EXIF Sample", fill=(255,255,255), font=FONT_B)
d.text((60, 128), "Rich EXIF metadata (camera, exposure, time)", fill=(240,245,255), font=FONT_S)
R = TiffImagePlugin.IFDRational
exif = Image.Exif()
exif[0x010F] = "AssetVault"
exif[0x0110] = "Sample Camera X1"
exif[0x0131] = "AssetVault Sample Generator"
exif[0x0132] = "2026:12:16 10:00:00"
exif[0x0112] = 1
exif[0x8769] = {
    0x829A: R(1, 125), 0x829D: R(28, 10), 0x8827: 100,
    0x9003: "2026:12:16 10:00:00", 0x9004: "2026:12:16 10:00:00",
    0x920A: R(50, 1), 0xA002: 1200, 0xA003: 800,
}
im.save("/tmp/06-camera-exif.jpg", "JPEG", quality=88, exif=exif)
print("regenerated")
