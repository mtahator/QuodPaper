"""Letter styles: what the font names of the PDF say, and what our LaTeX says. A font that is not known says nothing."""

import re
import unicodedata as U
import xml.etree.ElementTree as X
from collections import Counter, defaultdict

from draw import nz

# n upright, i italic, b bold, bi bold italic, s calligraphic, r script (rsfs), d blackboard, f fraktur, ss sans, tt typewriter
NAMES = (
    (r"^(rsfs|mathrsfs)", "r"),
    (r"^(cmbsy)", "bs"),
    (r"^(cmsy|txsys?\d*$|pxsys?\d*$|lmmathsymbols|newtxsy)", "s"),
    (r"^(msbm|txsyb|pxsyb|bbold|bbm|dsrom|dsserif)", "d"),
    (r"^(eusb)", "bs"),
    (r"^(eusm)", "s"),
    (r"^(pazomathblackboard)", "d"),
    (r"^(pazomath-bolditalic)", "bi"),
    (r"^(pazomath-italic)", "i"),
    (r"^(eufb)", "bf"),
    (r"^(eufm)", "f"),
    (r"^(cmssbx|cmssdc)", "bss"),
    (r"^(cmss|helvetica|arial|nimbussan)", "ss"),
    (r"^(cmtt|courier|nimbusmon)", "tt"),
    (r"^(cmmib|lmmathitalic.*bold|txbmi|rtxbmi|newtxbmi|libertinemathbmi)", "bi"),
    (r"^(cmmi|cmti|lmmathitalic|rtxmi|txmi$|newtxmi|libertinemathmi|pxmi)", "i"),
    (r"^(cmbxti)", "bi"),
    (r"^(cmbx|cmb\d|rtxb$|txb$)", "b"),
    (r"^(cmr|rtxr|txr$|pxr$|sfrm)", "n"),
    (r"^(standardsyml-slant|standardsymbolsl-slant)", "i"),
    (r"^(standardsyml|standardsymbolsl|symbol)", "n"),
)
BIG = r"^(cmex|lmmathextension|n?txex|pxex|esint|tex-mathx|mathx|yhmath|euex)"  # letters of these fonts are tall signs
ROMAN = r"^(nimbusrom|times|texgyretermes|linlibertine|stix|lmroman|texgyrepagella|palatino|urwpalladio|newtxr|xits)"
MATH = (
    ("MATHEMATICAL BOLD ITALIC", "bi"),
    ("MATHEMATICAL BOLD SCRIPT", "bs"),
    ("MATHEMATICAL BOLD FRAKTUR", "bf"),
    ("MATHEMATICAL SANS-SERIF", "ss"),
    ("MATHEMATICAL MONOSPACE", "tt"),
    ("MATHEMATICAL BOLD", "b"),
    ("MATHEMATICAL ITALIC", "i"),
    ("MATHEMATICAL SCRIPT", "s"),
    ("MATHEMATICAL FRAKTUR", "f"),
    ("MATHEMATICAL DOUBLE-STRUCK", "d"),
    ("SCRIPT CAPITAL", "s"),
    ("DOUBLE-STRUCK CAPITAL", "d"),
    ("BLACK-LETTER CAPITAL", "f"),
)
OWN = set("ℓℏℵℶℷℸð℘ıȷ")  # letters of one style only


def font_style(name):
    """The style a font stands for, or None when its name tells nothing."""
    n = re.sub(r"^[A-Z]{6}\+", "", name).replace(" ", "").lower()
    for rx, s in NAMES:
        if re.search(rx, n):
            return s
    if re.search(ROMAN, n):
        b = bool(re.search(r"bold|medi(?!um)|semibold|black|heavy", n))
        i = bool(re.search(r"ital|obli|slant", n))
        return {(0, 0): "n", (0, 1): "i", (1, 0): "b", (1, 1): "bi"}[b, i]
    return None


def of_char(c):  # a math letter of Unicode carries its style itself
    n = U.name(c, "")
    return next((s for k, s in MATH if n.startswith(k)), None)


def kind(c, s, ours=False):
    """The style as far as it can differ for this letter; "?" when it is not known."""
    if s is None:
        return "?"
    if s in ("s", "bs", "r", "d") and not ("A" <= c <= "Z" or (s == "d" and c in "1k")):
        return "i" if c.isalpha() else "n"  # the other signs of these fonts
    if c == "∂":
        return "b" if s.startswith("b") else "i"
    if "α" <= c <= "ω" or c in "ϵϕϑϱϖς":  # a small Greek letter: slanted, or bold and slanted
        return "bi" if s == "bi" or (s == "b" and not ours) else s if s == "b" else "i"
    return s


def counted(c):
    return c.isalnum() or c in "∇∂"


def pdf_styles(chars, fonts):
    """For every letter the styles it is printed in, in the order of the PDF."""
    D = defaultdict(list)
    for c, f in zip(chars, fonts):
        if re.search(BIG, re.sub(r"^[A-Z]{6}\+", "", f).replace(" ", "").lower()):
            continue
        for d in "o" if c in OWN else nz(c):
            s = of_char(c) or font_style(f)
            if c in OWN:
                D[c].append("?" if s is None else "b" if s.startswith("b") else "own")
            elif counted(d):
                D[d].append(("b" if s and s.startswith("b") else "n" if s else "?") if d == "∇" else kind(d, s))
    return D


VARIANT = {
    "normal": "n",
    "italic": "i",
    "bold": "b",
    "bold-italic": "bi",
    "script": "s",
    "bold-script": "bs",
    "double-struck": "d",
    "fraktur": "f",
    "bold-fraktur": "bf",
    "sans-serif": "ss",
    "bold-sans-serif": "bss",
    "sans-serif-italic": "ss",
    "monospace": "tt",
}


def our_styles(m, tex=""):
    """The same for a formula as MathML. It names both script alphabets alike, so the LaTeX tells which one it is."""
    D = defaultdict(list)
    rs = "\\mathscr" in tex
    script = "?" if rs and re.search(r"\\(mathcal|cal)(?![a-zA-Z])", tex) else "r" if rs else "s"
    r = X.fromstring(re.search(r"<math.*?</math>", m, re.S)[0])
    for e in r.iter():
        t = e.tag.split("}")[-1]
        x = e.text or ""
        if t not in ("mi", "mn", "mo", "mtext") or not x.strip():
            continue
        v = VARIANT.get(e.get("mathvariant") or "", None)
        if v is None:
            v = "i" if t == "mi" and len(x.strip()) == 1 else "n"
        for c in x:
            for d in "o" if c in OWN else nz(c):
                s = of_char(c) or v
                if c in OWN:
                    D[c].append("b" if s.startswith("b") else "own")
                elif counted(d):
                    s = script if s == "s" else s
                    D[d].append(("b" if s.startswith("b") else "n") if d == "∇" else kind(d, s, True))
    return D


def off_styles(P, O):
    """Letters whose styles are not the same, or not known: {letter: (print, ours)}."""
    d = {}
    for c in set(P) | set(O):
        a, b = P.get(c, []), O.get(c, [])
        if "?" in a + b or a != b:
            d[c] = (a, b)
    return d


SHAPES = {c: w for w in ("εϵ", "θϑ", "ρϱ", "πϖ", "σς", "κϰ", "*⋆") for c in w}  # two shapes of one letter
SWAP = {
    "φ": (r"\phi", r"\varphi"),
    "ϕ": (r"\phi", r"\varphi"),
    "ε": (r"\epsilon", r"\varepsilon"),
    "ϵ": (r"\epsilon", r"\varepsilon"),
}


def off_shapes(chars, shown):
    """Letters of which the PDF holds the other shape."""
    f = lambda s: Counter(c for c in s.replace("∗", "*").replace("∊", "ϵ") if c in SHAPES)
    a, b = f(chars), f(shown)
    return {c for c in a | b if a[c] != b[c]}


def twins(tex, chars, fonts):
    """The same LaTeX with one letter in its other shape, for letters whose shape the PDF does not tell for sure."""
    sure = all(f.lower().lstrip("+").startswith("cm") for c, f in zip(chars, fonts) if c in "εϵ")
    P = [SWAP["φ"]] + ([] if sure else [SWAP["ε"]])
    o = []
    for a, b in P:
        for m in re.finditer(rf"({re.escape(a)}|{re.escape(b)})(?![a-zA-Z])", tex):
            o.append(tex[: m.start()] + (b if m[1] == a else a) + tex[m.end() :])
    return o
