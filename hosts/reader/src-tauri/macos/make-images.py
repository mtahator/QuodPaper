"""Draw the images of the macOS package from the Quod mark (docs/design/macos-2026-12-24.md §6).

    python hosts/reader/src-tauri/macos/make-images.py

Writes ../icons/icon.icns (Apple's shape: a rounded square of 824 in a canvas of 1024, with a soft
shadow) and dmg-background.png (660x420 points, at two pixels a point). The mark, colours and fonts
are those of ../images/brand.py.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE.parent / "images"))
from brand import ACCENT, BOLD, DOT_DARK, DOT_LIGHT, FG, MUTED, REGULAR, RING_LIGHT, gradient, mark, text  # noqa: E402

TILE, EDGE = (0xFA, 0xF9, 0xF6), (0xDD, 0xD8, 0xCE)  # docs/brand/quod-app-icon-light.svg, as on the other systems


def icon() -> Image.Image:
    n, k = 1024, 2
    box, r = (100 * k, 100 * k, 924 * k, 924 * k), 185 * k
    shadow = Image.new("RGBA", (n * k, n * k), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle((box[0], box[1] + 12 * k, box[2], box[3] + 12 * k), r, fill=(0, 0, 0, 90))
    img = shadow.filter(ImageFilter.GaussianBlur(12 * k))
    ImageDraw.Draw(img).rounded_rectangle(box, r, fill=TILE, outline=EDGE, width=6 * k)
    # The mark as large in the tile as in the app's icon of the brand: 118.6 of 120.
    m = mark(round(824 * k * 118.64 / 120), RING_LIGHT, DOT_LIGHT)
    at = round(100 * k + 824 * k * (11.797 - 4) / 120)
    img.alpha_composite(m, (at, at))
    return img.resize((n, n), Image.LANCZOS)


def background() -> Image.Image:
    k = 2
    w, h = 660 * k, 420 * k
    img = gradient(w, h).convert("RGBA")
    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((60 * k, 90 * k, 300 * k, 330 * k), fill=(*ACCENT, 60))
    img = Image.alpha_composite(img, glow.filter(ImageFilter.GaussianBlur(40 * k)))
    d = ImageDraw.Draw(img)
    text(d, (w / 2, 56 * k), "QuodPaper", ImageFont.truetype(BOLD, 26 * k), FG)
    text(d, (w / 2, 86 * k), "Drag it to Applications", ImageFont.truetype(REGULAR, 14 * k), MUTED)
    # Finder writes the names black or white by the system's theme: a middle grey carries both.
    for x in (180, 480):
        d.rounded_rectangle(((x - 62) * k, 270 * k, (x + 62) * k, 294 * k), 12 * k, fill=(0x86, 0x8C, 0x98))
    d.line((290 * k, 210 * k, 366 * k, 210 * k), fill=DOT_DARK, width=4 * k)
    d.line((352 * k, 196 * k, 367 * k, 210 * k, 352 * k, 224 * k), fill=DOT_DARK, width=4 * k, joint="curve")
    return img.convert("RGB")


if __name__ == "__main__":
    icon().save(HERE.parent / "icons" / "icon.icns")
    background().save(HERE / "dmg-background.png", dpi=(144, 144))
    print("wrote icons/icon.icns, macos/dmg-background.png")
