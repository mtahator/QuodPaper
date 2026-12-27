"""Puts one small fault of letter style into a right answer: does the rule let it pass?   python faults.py cases.json"""

import json
import os
import random
import re
import sys

import numpy as np
from PIL import Image

from draw import close, signs_only
from gate import gate

STYLED = r"\\(mathcal|mathscr|mathbb|mathbf|bm|boldsymbol|mathfrak|mathrm)(?![a-zA-Z])\s*(?:\{([^{}]+)\}|(\\[a-zA-Z]+|\w))"
PLAIN = r"(?<![\\a-zA-Z{])[a-zA-Z](?![a-zA-Z}])"
CAPITAL = r"(?<![\\a-zA-Z{])[A-Z](?![a-zA-Z}])"
DIGIT = r"(?<![\\\w{])\d(?![\w}])"


def one(s, pattern, new, rnd):
    m = list(re.finditer(pattern, s))
    if not m:
        return None
    m = rnd.choice(m)
    return s[: m.start()] + new(m) + s[m.end() :]


def add(name, pattern):
    return lambda s, r: one(s, pattern, lambda m: f"\\{name}{{{m[0]}}}", r)


def twin(a, b):
    return lambda s, r: one(s, rf"\\({a}|{b})(?![a-zA-Z])", lambda m: "\\" + (b if m[1] == a else a), r)


KINDS = {
    "style lost": lambda s, r: one(s, STYLED, lambda m: " " + (m[2] or m[3]), r),
    "bold added": add("mathbf", PLAIN),
    "bold italic added": add("bm", PLAIN),
    "upright": add("mathrm", PLAIN),
    "script added": add("mathcal", CAPITAL),
    "blackboard added": add("mathbb", CAPITAL),
    "bold digit": add("mathbf", DIGIT),
    "phi": twin("phi", "varphi"),
    "epsilon": twin("epsilon", "varepsilon"),
    "theta": twin("theta", "vartheta"),
}


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(sys.argv[1]))
    right = faults = passed = 0
    for i, r in enumerate(json.load(open(sys.argv[1], encoding="utf8"))):
        crop = np.array(Image.open(os.path.join(here, r["crop"])).convert("L"))
        look = lambda t: gate(crop, t, r["chars"], r["sizes"], fonts=r["fonts"])[0] == "ocr"
        if not look(r["want"]):
            continue  # a fault in an equation the rule never keeps shows nothing
        right += 1
        for k, (kind, f) in enumerate(KINDS.items()):
            t = f(r["want"], random.Random(100 * i + k))
            if not t or not signs_only(t):
                continue
            faults += 1
            if look(t):
                passed += 1
                print("let through:", r["name"], kind, t)
    print("right answers kept", right, "| faults", faults, "| let through", passed)
    close()
