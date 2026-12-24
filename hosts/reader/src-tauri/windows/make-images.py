"""Draw the installer images from the Quod mark (docs/design/first-run-setup.md).

    python hosts/reader/src-tauri/windows/make-images.py

Writes sidebar.bmp (164x314, welcome and finish pages) and header.bmp (150x57, the other pages)
next to this file. Needs Pillow and the Inter font (Windows: C:/Windows/Fonts, or INTER_BOLD).
The mark is the C4 ring of docs/brand: ring centre (44, 44), radii 35.3 and 24.7, the notch a
circle of radius 16 at (67.5, 67.5), the dot radius 10.6 at the same place.
"""

import os
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).parent
S = 4  # supersampling
FONTS = Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"
BOLD = os.environ.get("INTER_BOLD", str(FONTS / "Inter-Bold-slnt=0.ttf"))
REGULAR = os.environ.get("INTER_REGULAR", str(FONTS / "Inter-Regular-slnt=0.ttf"))

# Dark theme tokens (ui/kit/src/tokens.css) and brand colours (docs/brand/README.md).
BG_TOP, BG_BOTTOM = (0x22, 0x25, 0x2B), (0x12, 0x14, 0x17)
RING_DARK, DOT_DARK = (0xF3, 0xF4, 0xF6), (0xF0, 0x5D, 0x46)
RING_LIGHT, DOT_LIGHT = (0x14, 0x14, 0x13), (0xD1, 0x3B, 0x24)
FG, MUTED, ACCENT = (0xE6, 0xE8, 0xEC), (0xA3, 0xA9, 0xB4), (0x7A, 0xA7, 0xF7)


def mark(size: int, ring: tuple, dot: tuple) -> Image.Image:
    """The mark on a transparent square of `size` pixels (drawn at S times and reduced)."""
    n = size * S
    k = n / 100
    c = lambda x, y, r: (k * (x - r), k * (y - r), k * (x + r), k * (y + r))  # noqa: E731
    shape = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(shape)
    d.ellipse(c(44, 44, 35.3), fill=255)
    d.ellipse(c(44, 44, 24.7), fill=0)
    d.ellipse(c(67.5, 67.5, 16), fill=0)
    img = Image.new("RGBA", (n, n), (*ring, 0))
    img.putalpha(shape)
    dot_layer = Image.new("L", (n, n), 0)
    ImageDraw.Draw(dot_layer).ellipse(c(67.5, 67.5, 10.6), fill=255)
    img.paste(Image.new("RGBA", (n, n), (*dot, 255)), (0, 0), dot_layer)
    return img.resize((size, size), Image.LANCZOS)


def gradient(w: int, h: int) -> Image.Image:
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        t = y / (h - 1)
        col = tuple(round(a + (b - a) * t) for a, b in zip(BG_TOP, BG_BOTTOM))
        for x in range(w):
            px[x, y] = col
    return img


def text(draw: ImageDraw.ImageDraw, xy, s: str, font: ImageFont.FreeTypeFont, fill, anchor="mm") -> None:
    draw.text(xy, s, font=font, fill=fill, anchor=anchor)


def sidebar() -> Image.Image:
    w, h = 164 * S, 314 * S
    img = gradient(w, h).convert("RGBA")
    # A soft accent glow behind the mark.
    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((w * 0.08, 30 * S, w * 0.92, 170 * S), fill=(*ACCENT, 70))
    img = Image.alpha_composite(img, glow.filter(ImageFilter.GaussianBlur(22 * S)))
    m = mark(84 * S, RING_DARK, DOT_DARK)
    img.alpha_composite(m, ((w - m.width) // 2, 52 * S))
    d = ImageDraw.Draw(img)
    text(d, (w / 2, 168 * S), "QuodPaper", ImageFont.truetype(BOLD, 21 * S), FG)
    d.rounded_rectangle((w / 2 - 14 * S, 186 * S, w / 2 + 14 * S, 188 * S), radius=S, fill=DOT_DARK)
    small = ImageFont.truetype(REGULAR, 11 * S)
    for i, line in enumerate(("The paper reader", "that shows its work")):
        text(d, (w / 2, (206 + 15 * i) * S), line, small, MUTED)
    text(d, (w / 2, 296 * S), "Open source · Apache-2.0", ImageFont.truetype(REGULAR, 9 * S), (0x6B, 0x72, 0x80))
    return img.convert("RGB").resize((164, 314), Image.LANCZOS)


def header() -> Image.Image:
    w, h = 150 * S, 57 * S
    img = Image.new("RGBA", (w, h), (255, 255, 255, 255))
    m = mark(36 * S, RING_LIGHT, DOT_LIGHT)
    img.alpha_composite(m, (w - m.width - 8 * S, (h - m.height) // 2))
    return img.convert("RGB").resize((150, 57), Image.LANCZOS)


if __name__ == "__main__":
    sidebar().save(HERE / "sidebar.bmp")
    header().save(HERE / "header.bmp")
    print("wrote", HERE / "sidebar.bmp", HERE / "header.bmp")
