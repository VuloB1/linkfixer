"""Genera PNG, ICO y la marca transparente desde el logo de Android.
Uso: python assets/make_icon.py  (requiere Pillow)"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent
SRC = ROOT / "logo-src.png"
CYAN = (32, 229, 221, 255)


def knock_out_dark(im: Image.Image) -> Image.Image:
    rgba = im.convert("RGBA")
    px = rgba.load()
    w, h = rgba.size
    for y in range(h):
        for x in range(w):
            r, g, b, _ = px[x, y]
            if r < 40 and g < 40 and b < 40:
                px[x, y] = (0, 0, 0, 0)
            else:
                px[x, y] = CYAN
    return rgba


def main() -> None:
    src = Image.open(SRC).convert("RGBA")
    tile = src.resize((256, 256), Image.LANCZOS)
    tile.save(ROOT / "icon-256.png")
    for size in (128, 64, 48, 32, 16):
        tile.resize((size, size), Image.LANCZOS).save(ROOT / f"icon-{size}.png")
    tile.save(
        ROOT / "app.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    knock_out_dark(src).resize((128, 128), Image.LANCZOS).save(ROOT / "mark.png")
    print("iconos generados en assets/")


if __name__ == "__main__":
    main()
