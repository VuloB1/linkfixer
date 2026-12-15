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

thick_line([(40, 70), (90, 186), (136, 70)], WHITE)          # V
thick_line([(188, 70), (188, 186)], GREEN)                   # K stem
thick_line([(216, 70), (188, 122)], GREEN)                   # K upper arm
thick_line([(194, 128), (222, 186)], GREEN)                  # K lower leg

base = img.resize((256, 256), Image.LANCZOS)
base.save("assets/icon-256.png")
for size in (128, 64, 48, 32, 16):
    base.resize((size, size), Image.LANCZOS).save(f"assets/icon-{size}.png")
base.save("assets/app.ico", format="ICO",
          sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("iconos generados en assets/")