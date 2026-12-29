"""Draws LaTeX with KaTeX in the web view that Windows already has (Edge), without a LaTeX installation."""

import io
import os

import numpy as np
from PIL import Image
from playwright.sync_api import sync_playwright

from picture import trim

K = os.path.abspath(
    os.environ.get("KATEX_DIR") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "katex")
).replace("\\", "/")


class Web:
    def __init__(s):
        s.p = sync_playwright().start()
        s.b = s.p.chromium.launch(channel="msedge", headless=True)
        s.g = s.b.new_page(viewport={"width": 2400, "height": 1400}, device_scale_factor=2)
        html = "<!doctype html><meta charset=utf8><link rel=stylesheet href=katex.min.css><script src=katex.min.js></script><style>body{margin:30px;background:#fff}#o{display:inline-block;padding:14px 10px;font-size:21px;white-space:nowrap}.katex-display{margin:0}math{display:inline math;math-style:normal}</style><div id=o></div>"
        page = K + "/page.html"
        # Never rewrite the page while another program may be opening it: that one would get an empty page.
        if not os.path.exists(page) or open(page).read() != html:
            own = f"{page}.{os.getpid()}"
            with open(own, "w") as f:
                f.write(html)
            os.replace(own, page)
        s.g.goto("file:///" + page)
        assert s.g.evaluate("typeof katex") == "object", "the page with KaTeX could not be loaded"

    def shot(s):
        s.g.evaluate("document.fonts.ready")
        return trim(np.array(Image.open(io.BytesIO(s.g.locator("#o").screenshot())).convert("L")))

    def katex(s, l):
        e = s.g.evaluate(
            "l=>{try{katex.render(l,o,{displayMode:true,throwOnError:true,strict:false,trust:false,maxExpand:200});return ''}catch(e){return String(e.message)}}",
            l,
        )
        return (None, e[:200]) if e else (s.shot(), "")

    def close(s):
        s.b.close()
        s.p.stop()
