"""Render assets/icon.ico, icon.png and logo/glyph.png from the shapes in assets/logo/app.svg (PIL only)."""
import math
from PIL import Image, ImageDraw

S = 1024  # draw size, 4 px per svg unit
K = S / 256
DX, DY, W = -14, -10, 26


def arc(cx, cy, r, steps=40):
    return [(cx + r * math.cos(math.pi + math.pi * i / steps), cy + r * math.sin(math.pi + math.pi * i / steps)) for i in range(steps + 1)]


def strokes():
    left = [(60, 192), (60, 108)] + arc(94, 108, 34) + [(128, 192)]
    right = arc(162, 108, 34) + [(196, 168)]
    head = [(168, 140), (196, 168), (224, 140)]
    return [left, right, head]


def render(bg=True, fill=(35, 131, 226, 255)):
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    if bg:
        d.rounded_rectangle([0, 0, S - 1, S - 1], radius=58 * K, fill=fill)
    r = W * K / 2
    for pts in strokes():
        p = [((x + DX) * K, (y + DY) * K) for x, y in pts]
        d.line(p, fill="white", width=int(W * K))
        for x, y in p[:1] + p[-1:] + p[1:-1:6]:
            d.ellipse([x - r, y - r, x + r, y + r], fill="white")
    return img


if __name__ == "__main__":
    big = render()
    sizes = [(16, 16), (32, 32), (48, 48), (256, 256)]
    big.resize((256, 256), Image.LANCZOS).save("assets/icon.ico", sizes=sizes)
    big.resize((256, 256), Image.LANCZOS).save("assets/icon.png")
    # White glyph only; the app draws the accent tile behind it.
    # Window icon per theme; hex values are the `acc` colors in crates/app/ui/theme.slint.
    for name, hx in [("dark", "2383e2"), ("light", "2383e2"), ("mocha", "d9730d"), ("ocean", "079de3"), ("matcha", "73a15c"), ("snow", "3b8fd6"), ("sakura", "d96b8e")]:
        rgb = tuple(int(hx[i:i + 2], 16) for i in (0, 2, 4))
        render(fill=rgb + (255,)).resize((64, 64), Image.LANCZOS).save(f"assets/logo/icon-{name}.png")
    render(bg=False).resize((256, 256), Image.LANCZOS).save("assets/logo/glyph.png")
