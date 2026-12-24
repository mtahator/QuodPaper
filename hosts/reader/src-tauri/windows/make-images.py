"""Draw the images of the Windows installer from the Quod mark (docs/design/first-run-setup.md).

    python hosts/reader/src-tauri/windows/make-images.py

Writes sidebar.bmp (164x314, welcome and finish pages) and header.bmp (150x57, the other pages)
next to this file. The mark, colours and fonts are those of ../images/brand.py.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE.parent / "images"))
from brand import ACCENT, BOLD, DOT_DARK, DOT_LIGHT, FG, MUTED, REGULAR, RING_DARK, RING_LIGHT, S, gradient, mark, text  # noqa: E402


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
