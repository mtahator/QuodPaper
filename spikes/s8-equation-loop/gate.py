"""May the first LaTeX stay as it is? Decided without a language model.

python gate.py cases.json        what the rule says of every first reading
"""

import json
import os
import re
import sys
import unicodedata as U
import xml.etree.ElementTree as ET
from collections import Counter

import numpy as np
from PIL import Image

from draw import accs, close, draw, nz, pacc
from harness import Text, az, off, tidy, undot
from levels import far_levels, our_levels, pdf_levels
from parts import look, pair
from style import off_shapes, off_styles, our_styles, pdf_styles, twins


def feats(crop, got, chars, sizes):
    f = dict(draw=0)
    if not got.strip():
        return f
    cur = tidy(got) if draw(got)[2] else got
    p, e, m = draw(cur)
    if not m:
        return f
    T = Text(chars)
    cur = undot(cur, T, chars)
    p, e, m = draw(cur)
    f["draw"] = 1
    mi, ex = T.diff(m)
    LV = pdf_levels(chars, sizes) if sizes and len(sizes) == len(chars) else None
    f.update(
        n=T.n,
        far=T.far(m),
        mi=sum(mi.values()),
        ex=sum(ex.values()),
        az=len(az(mi)) + len(az(ex)),
        good=int(T.good(m)),
        acc=off(accs(m), pacc(chars)),
        lvfar=far_levels(LV, our_levels(m)),
    )
    P, Q = look(crop), look(p)
    M, left = pair(P, Q)
    L = sorted(x[1] for x in M if x) or [0]
    f.update(
        atoms=len(P["O"]),
        none=sum(x is None for x in M),
        left=len(left),
        low=round(L[0], 2),
        q10=round(L[len(L) // 10], 2),
        mean=round(float(np.mean(L)), 3),
        pieces=sum(P["O"][i]["n"] != Q["O"][x[0]]["n"] for i, x in enumerate(M) if x),
        ra=round((crop.shape[1] / crop.shape[0]) / (p.shape[1] / p.shape[0]), 2),
        tex=cur,
    )
    # where every pair stands, in letter heights, after the common stretch of the line
    W = [(P["O"][i]["b"], Q["O"][x[0]]["b"]) for i, x in enumerate(M) if x]
    if len(W) > 3:
        y = lambda b, H: ((b[1] + b[3]) / 2) / H
        d = np.array([y(a, P["H"]) - y(b, Q["H"]) for a, b in W])
        f["shift"] = round(float(np.max(np.abs(d - np.median(d)))), 2)
        s = np.array([np.log(((a[3] - a[1]) / P["H"] + 0.1) / ((b[3] - b[1]) / Q["H"] + 0.1)) for a, b in W])
        f["scale"] = round(float(np.max(np.abs(s - np.median(s)))), 2)
    return f


BIG = set("()∫ΣΠ")
OTHER = ",;↓↑←→*|"


def extra(chars, m):  # signs the bag of letters leaves out
    r = ET.fromstring(re.search(r"<math.*?</math>", m, re.S)[0])
    f = lambda s: Counter(c for c in nz(s) if c in OTHER)
    a = f(chars)
    b = f("".join(e.text or "" for e in r.iter() if e.tag.split("}")[-1] in ("mi", "mn", "mo", "mtext")))
    return a, b


def points(s):
    return sum(
        {"…": 3, "⋯": 3, "⋮": 3, "⋱": 3}.get(c, int(c in ".·⋅")) for c in s
    )  # every point on the line, so that two are not taken for three


def shown(m):
    return "".join(
        e.text or ""
        for e in ET.fromstring(re.search(r"<math.*?</math>", m, re.S)[0]).iter()
        if e.tag.split("}")[-1] in ("mi", "mn", "mo", "mtext")
    )


SKIP = set(
    "()∫ΣΠ∑∏~^¯→ˆ˜¨ˇ`´'\"…⋯⋮⋱.·⋅"
)  # tall signs come in odd pieces; accents, primes and points have their own checks


def others(s):
    return Counter(c for c in nz(s) if not c.isalnum() and c not in SKIP and U.category(c)[0] not in "MCZ")


def likeness(P, p):  # how alike the print and a drawing are, part by part
    M, _ = pair(P, look(p))
    return sum(x[1] for x in M if x)


def gate(
    crop, got, chars, sizes, text=True, fonts=None
):  # both must hold: the signs are the PDF's own, and every part stands where the print has it
    if not text or not chars:
        return "harness", "no text in the PDF", {}
    f = feats(crop, got, chars, sizes)
    if not f["draw"]:
        return "harness", "not drawable", f
    if not f["good"]:
        return "harness", "the PDF's text is no measure", f
    m = draw(f["tex"])[2]
    mi, ex = Text(chars).diff(m)
    a, b = extra(chars, m)
    if points(chars) != points(shown(m)):
        return "harness", "points differ", f
    if mi or set(ex) - BIG:
        return "harness", "letters differ", f
    if f["acc"] or f["lvfar"]:
        return "harness", "accents or levels differ", f
    p, q = others(chars), others(shown(m) + "√" * len(re.findall(r"<m(?:sqrt|root)\b", m)))
    f["odd"] = "".join(sorted((p - q).elements())) + " / " + "".join(sorted((q - p).elements()))
    if p != q:
        return "harness", "other signs differ", f
    if any(a[c] != b[c] for c in OTHER[:-1]):
        return "harness", "small signs differ", f
    if not fonts or len(fonts) != len(chars):
        return "harness", "no fonts", f
    f["style"] = off_styles(pdf_styles(chars, fonts), our_styles(m, f["tex"]))
    if f["style"]:
        no = any("?" in a + b for a, b in f["style"].values())
        return "harness", "a font tells no style" if no else "letter styles differ", f
    if off_shapes(chars, shown(m)):
        return "harness", "letter shapes differ", f
    if f["none"] or f["left"] or f["pieces"]:
        return "harness", "parts without a partner", f
    if f.get("shift", 9 if f["atoms"] > 3 else 0) >= 0.3:
        return "harness", "a part stands elsewhere", f
    if f["low"] < 0.4:
        return "harness", "a part looks different", f
    T = twins(f["tex"], chars, fonts)
    if T:
        P = look(crop)
        best = likeness(P, draw(f["tex"])[0])
        f["twin"] = round(best - max(likeness(P, draw(t)[0]) for t in T), 2)
        if f["twin"] < 0.05:
            return "harness", "a letter may have its other shape", f
    return "ocr", "text and picture", f


if __name__ == "__main__":
    from score import right

    here = os.path.dirname(os.path.abspath(sys.argv[1]))
    n = Counter()
    for r in json.load(open(sys.argv[1], encoding="utf8")):
        g, why, f = gate(
            np.array(Image.open(os.path.join(here, r["crop"])).convert("L")),
            r["got"],
            r["chars"],
            r.get("sizes"),
            fonts=r.get("fonts"),
        )
        ok = right(f.get("tex") or r["got"], r["want"])
        n[(g, ok)] += 1
        print(r["name"], g, why, "right" if ok else "wrong")
    print(
        "kept and right",
        n[("ocr", True)],
        "kept but wrong",
        n[("ocr", False)],
        "sent on",
        n[("harness", True)] + n[("harness", False)],
    )
    close()
