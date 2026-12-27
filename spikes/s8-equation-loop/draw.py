# one KaTeX page in a thread of its own; draw() gives picture, the signs it holds and its shape, or the error
import queue
import re
import threading
import unicodedata as U
import xml.etree.ElementTree as X
from collections import Counter


Q = queue.Queue()
CACHE = {}


def _run():
    from web import Web

    w = Web()
    w.g.evaluate(
        "window.mm=l=>{try{return katex.renderToString(l,{displayMode:true,output:'mathml',throwOnError:true,strict:false,maxExpand:200})}catch(e){return ''}}"
    )
    while 1:
        l, box, ev = Q.get()
        if l is None:
            w.close()
            ev.set()
            return
        if l.startswith("\0"):  # only the signs, no picture: enough for scoring, and nothing can be late
            box.append(w.g.evaluate("l=>mm(l)", l[1:]))
            ev.set()
            continue
        for _ in range(4):  # a slow computer is no fault of the LaTeX: try again
            m = w.g.evaluate("l=>mm(l)", l)
            try:
                p, e = w.katex(l)
            except Exception as x:
                p, e = None, str(x)[:200]
            if p is not None or not m:
                break
            w.g.wait_for_timeout(300)
        box.append((p, e, m if p is not None else ""))
        ev.set()


_t = None


def draw(l):
    global _t
    if l in CACHE:
        return CACHE[l]
    if _t is None:
        _t = threading.Thread(target=_run, daemon=True)
        _t.start()
    if not l.strip():
        return (None, "it is empty", "")
    b = []
    ev = threading.Event()
    Q.put((l, b, ev))
    ev.wait(60)
    r = b[0] if b else (None, "timeout", "")
    CACHE[l] = r
    return r


def signs_only(l):
    """The MathML of a formula, without drawing it."""
    global _t
    if not l.strip():
        return ""
    if _t is None:
        _t = threading.Thread(target=_run, daemon=True)
        _t.start()
    b = []
    ev = threading.Event()
    Q.put(("\0" + l, b, ev))
    ev.wait(60)
    assert b, "the renderer does not answer"
    return b[0]


def close():
    if _t:
        ev = threading.Event()
        Q.put((None, None, ev))
        ev.wait(10)


ONE = {
    "−": "-",
    "–": "-",
    "∗": "*",
    "⋆": "*",
    "′": "'",
    "’": "'",
    "∣": "|",
    "‖": "||",
    "∥": "||",
    "⟨": "<",
    "⟩": ">",
    "〈": "<",
    "〉": ">",
    "⋅": ".",
    "˙": "·",
    "∼": "~",
    "˜": "~",
    "‾": "¯",
    "ˉ": "¯",
    "_": "_",
    "ˆ": "^",
    "∇": "∇",
    "△": "Δ",
    "∆": "Δ",
    "Ω": "Ω",
    "µ": "μ",
    "⟶": "→",
    "⟵": "←",
    "⇒": "⟹",
    "⇔": "⟺",
    "…": "...",
    "⋯": "...",
    "ϕ": "φ",
    "ϵ": "ε",
    "ϱ": "ρ",
    "ϑ": "θ",
    "ϖ": "π",
    "ς": "ς",
    "ı": "i",
    "ȷ": "j",
    "\u2061": "",
    "\u2063": "",
    "\u200b": "",
    "\u0304": "¯",
    "\u0302": "^",
    "\u0303": "~",
    "\u0307": "·",
    "≔": ":=",
    "≕": "=:",
    "∖": "\\",
    "⊺": "⊤",
    "̸": "/",
}


def nz(s):
    s = s.replace("\u2061", "")
    s = "".join(ONE.get(c, c) for c in s)
    s = U.normalize("NFKC", s)
    s = "".join(ONE.get(c, c) for c in s)
    return re.sub(r"\s+", "", s)


def shape(m):  # the formula as a line of text, without spaces, letter styles and column alignment
    if not m:
        return ""
    r = X.fromstring(re.search(r"<math.*?</math>", m, re.S)[0].replace("&nbsp;", " "))
    t = lambda e: e.tag.split("}")[-1]
    g = lambda s: "{" + s + "}"

    def f(e):
        n = t(e)
        k = [c for c in e]
        if n in ("annotation", "mspace"):
            return ""
        if n in ("mi", "mn", "mo", "mtext", "ms") and not k:
            return nz(e.text or "")
        if n == "mphantom":
            return ""
        a = [f(c) for c in k]
        if n == "mfrac":
            return "frac" + g(a[0]) + g(a[1])
        if n == "msqrt":
            return "root" + g("".join(a))
        if n == "mroot":
            return "root[" + a[1] + "]" + g(a[0])
        if n in ("msub", "munder"):
            return a[0] + "_" + g(a[1])
        if n in ("msup",):
            return a[0] + "^" + g(a[1])
        if n == "munder" and a[1] in ("←", "_", "¯"):
            return "under[" + a[1] + "]" + g(a[0])
        if n == "mover":
            return (
                ("acc[" + a[1] + "]" + g(a[0]))
                if e.get("accent") == "true" or a[1] in ("¯", "^", "~", "·", "··", "→", "⏞", "˘", "ˇ")
                else a[0] + "^" + g(a[1])
            )
        if n in ("msubsup", "munderover"):
            return a[0] + "_" + g(a[1]) + "^" + g(a[2])
        if n == "mtable":
            return "[[" + ";;".join(x for x in a) + "]]"
        if n == "mtr":
            return "&".join(a)
        return "".join(a)

    s = f(r)
    s = re.sub(r"[_^]\{\}", "", s)
    s = re.sub(r"\{\}", "", s)
    s = s.replace("∬", "∫∫").replace("∭", "∫∫∫").replace("∣", "|")
    return s


def loose(m):  # equal when the same signs stand in the same places: columns and trailing stop do not count
    s = shape(m)
    s = re.sub(r"&+", "&", s)
    s = s.replace("&", "").replace("[[", "").replace("]]", "").replace(";;", "")
    s = re.sub(r"acc\[·\]\{acc\[·\]\{(.*?)\}\}", r"acc[··]{\1}", s)
    s = re.sub(r"(\^\{[^{}]*\})(_\{[^{}]*\})", r"\2\1", s)
    s = re.sub(r"lim_\{(←|→)\}_\{", r"lim_{\1", s)
    s = re.sub(r"lim_\{(←|→)_\{(\w+)\}\}", r"lim_{\1\2}", s)
    s = s.replace("^{'}", "'").replace("^{''}", "''")
    return s.rstrip(".,;")


def signs(m):  # what is drawn, as a bag of letters and digits
    if not m:
        return Counter()
    r = X.fromstring(re.search(r"<math.*?</math>", m, re.S)[0])
    return bag(
        "".join((e.text or "") for e in r.iter() if e.tag.split("}")[-1] in ("mi", "mn", "mo", "mtext"))
    )


def bag(s):
    return Counter(
        c
        for c in nz(s).translate(
            {
                ord(k): v
                for k, v in {
                    "⟹": "=",
                    "⟺": "=",
                    "⟸": "=",
                    "≅": "=",
                    "≠": "=",
                    "∬": "∫∫",
                    "∭": "∫∫∫",
                    "≇": "=",
                    "≃": "",
                    "⊨": "=",
                    "∏": "Π",
                    "∑": "Σ",
                }.items()
            }
        )
        if c.isalnum() or c in "()+=∂∇∫∈≤≥±×†∞"
    )


AC = {
    "˙": "dot",
    "̇": "dot",
    "¨": "two dots",
    "̈": "two dots",
    "ˆ": "hat",
    "̂": "hat",
    "^": "hat",
    "˜": "tilde",
    "̃": "tilde",
    "⃗": "arrow",
    "→": "arrow",
    "ˇ": "caron",
    "̌": "caron",
    "˘": "breve",
    "̆": "breve",
    "´": "acute",
    "`": "grave",
    "̀": "grave",
    "́": "acute",
    "~": "tilde",
}


def accs(m):
    if not m:
        return Counter()
    r = X.fromstring(re.search(r"<math.*?</math>", m, re.S)[0])
    return Counter(
        AC[(e[1].text or "").strip()]
        for e in r.iter()
        if e.tag.split("}")[-1] == "mover"
        and len(e) == 2
        and (e[1].text or "").strip() in AC
        and e.get("accent") == "true"
    )


def pacc(t):
    return Counter(AC[c] for c in t if c in AC and c not in "→~^")
