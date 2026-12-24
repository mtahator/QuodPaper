"""The Quod mark, its colours and fonts, for the images of every installer (docs/design/first-run-setup.md).

Needs Pillow and the Inter font (Windows: C:/Windows/Fonts, or INTER_BOLD and INTER_REGULAR).
The mark is the C4 ring of docs/brand: ring centre (44, 44), radii 35.3 and 24.7, the notch a
circle of radius 16 at (67.5, 67.5), the dot radius 10.6 at the same place.
"""

import os
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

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
