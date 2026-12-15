"""Genera los PNG e ICO del logo desde la misma geometria que assets/icon.svg.
Uso: python assets/make_icon.py  (requiere Pillow)"""
from PIL import Image, ImageDraw

S = 4  # supersampling
W = 256 * S
TILE = (21, 23, 29, 255)        # #15171D
WHITE = (242, 244, 248, 255)    # #F2F4F8
GREEN = (62, 213, 152, 255)     # #3ED598
HAIR = (255, 255, 255, 26)      # white 10%

def p(x, y):
    return (x * S, y * S)

img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([10*S, 10*S, 246*S, 246*S], radius=54*S, fill=TILE)
d.rounded_rectangle([19*S, 19*S, 237*S, 237*S], radius=47*S, outline=HAIR, width=2*S)

def thick_line(points, color, width=28):
    pts = [p(x, y) for x, y in points]
    d.line(pts, fill=color, width=width*S, joint="curve")
    r = width*S // 2
    for x, y in [pts[0], pts[-1]]:
        d.ellipse([x-r, y-r, x+r, y+r], fill=color)

thick_line([(46, 70), (94, 186), (142, 70)], WHITE)          # V
thick_line([(184, 70), (184, 186)], GREEN)                   # K stem
thick_line([(212, 70), (184, 122)], GREEN)                   # K upper arm
thick_line([(190, 128), (218, 186)], GREEN)                  # K lower leg

link = Image.new("RGBA", (W, W), (0, 0, 0, 0))
ld = ImageDraw.Draw(link)
for color, width in [(TILE, 21), (WHITE, 12)]:
    for x0 in (78, 120):
        ld.rounded_rectangle([x0*S, 112*S, (x0+58)*S, 144*S], radius=16*S,
                             outline=color, width=width*S)
link = link.rotate(45, resample=Image.BICUBIC, center=(128*S, 128*S))
img.alpha_composite(link)

base = img.resize((256, 256), Image.LANCZOS)
base.save("assets/icon-256.png")
for size in (128, 64, 48, 32, 16):
    base.resize((size, size), Image.LANCZOS).save(f"assets/icon-{size}.png")
base.save("assets/app.ico", format="ICO",
          sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("iconos generados en assets/")