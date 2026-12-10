"""Build NSIS wizard art from assets/logo/glyph.png. Run from repo root."""
from PIL import Image, ImageDraw, ImageFont

ACC = (35, 131, 226)
glyph = Image.open("assets/logo/glyph.png").convert("RGBA")


def font(size):
    try:
        return ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf", size)
    except OSError:
        return ImageFont.load_default()


# Welcome/finish side panel: 164x314 is the MUI2 size.
side = Image.new("RGB", (164, 314), ACC)
g = glyph.resize((96, 96), Image.LANCZOS)
side.paste(g, ((164 - 96) // 2, 70), g)
d = ImageDraw.Draw(side)
f = font(20)
w = d.textlength("MediaGrab", font=f)
d.text(((164 - w) / 2, 180), "MediaGrab", font=f, fill="white")
side.save("installer/wizard.bmp")

# Page header: 150x57 is the MUI2 size; header background is white.
head = Image.new("RGB", (150, 57), "white")
tile = Image.new("RGBA", (41, 41), (0, 0, 0, 0))
ImageDraw.Draw(tile).rounded_rectangle((0, 0, 40, 40), radius=9, fill=ACC)
small = glyph.resize((41, 41), Image.LANCZOS)
tile.alpha_composite(small)
head.paste(tile, (150 - 41 - 8, 8), tile)
head.save("installer/header.bmp")
