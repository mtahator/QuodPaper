# The size of a character in the PDF tells its level: on the line, index, or index of an index
import re
import xml.etree.ElementTree as X
from collections import Counter, defaultdict

from draw import nz


def pdf_levels(chars, sizes):
    P = [(nz(c), z) for c, z in zip(chars, sizes) if c.isalnum()]
    P = [(c, z) for c, z in P if len(c) == 1]
    if len(P) < 5:
        return None
    Z = Counter(round(z, 1) for _, z in P)
    base = max(z for z, n in Z.items() if n >= max(1, 0.04 * len(P)))
    D = defaultdict(Counter)
    for c, z in P:
        D[c][0 if z / base >= 0.86 else 1 if z / base >= 0.6 else 2] += 1
    return D


def our_levels(m):
    if not m:
        return None
    r = X.fromstring(re.search(r"<math.*?</math>", m, re.S)[0])
    D = defaultdict(Counter)
    t = lambda e: e.tag.split("}")[-1]

    def w(e, disp, d):
        n = t(e)
        k = list(e)
        if n == "annotation":
            return
        if n == "mstyle":
            if e.get("scriptlevel") is not None:
                d = int(e.get("scriptlevel"))
            if e.get("displaystyle") is not None:
                disp = e.get("displaystyle") == "true"
        if not k:
            for c in nz(e.text or ""):
                if c.isalnum():
                    D[c][min(d, 2)] += 1
            return
        if n == "mfrac":
            for c in k:
                w(c, False, d if disp else d + 1)
            return
        if n in ("msub", "msup", "msubsup", "munder", "mover", "munderover"):
            w(k[0], disp, d)
            for c in k[1:]:
                w(c, False, d if e.get("accent") == "true" else d + 1)
            return
        if n == "mroot":
            w(k[0], disp, d)
            w(k[1], False, 2)
            return
        for c in k:
            w(c, disp, d)

    w(r, True, 0)
    return D


def off_levels(P, O):  # signs whose number agrees but whose level does not
    if not P or not O:
        return {}
    return {
        c: (P[c], O[c]) for c in P if c in O and sum(P[c].values()) == sum(O[c].values()) and P[c] != O[c]
    }


def far_levels(P, O):
    return sum(sum((a - b).values()) for a, b in off_levels(P, O).values())


def say_levels(x):
    N = {0: "on the line", 1: "small", 2: "smallest"}
    f = lambda c: " + ".join(f"{n}× {N[k]}" for k, n in sorted(c.items()))
    return "; ".join(f"{c}: print {f(a)}, ours {f(b)}" for c, (a, b) in list(x.items())[:12])
