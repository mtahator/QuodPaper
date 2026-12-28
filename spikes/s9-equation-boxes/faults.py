"""Put one fault into the known LaTeX of every equation, in many ways: none may be called sure.

    python faults.py <dir of make.py> <faults.json>

Writes `[{ name, page, x, y, latex: [[kind, LaTeX], …] }]`; the first kind is `right`. A fault that
draws the same signs in the same places as the right LaTeX is no fault and is left out.
"""

import importlib.util
import json
import random
import re
import sys
from pathlib import Path

HERE = Path(__file__).parent
LOOP = HERE.parent / "s8-equation-loop"
sys.path.insert(0, str(LOOP))
from draw import close, loose, signs_only  # noqa: E402

spec = importlib.util.spec_from_file_location("style_faults", LOOP / "faults.py")
style = importlib.util.module_from_spec(spec)
spec.loader.exec_module(style)

LETTER = r"(?<![\\a-zA-Z{])[a-zA-Z](?![a-zA-Z])|(?<=[_^]\{)[a-zA-Z](?=[}+\-,=])"
one = style.one


def swapped(s, rnd):
    """Two different letters change places: the same signs, elsewhere."""
    m = [(x.start(), x[0]) for x in re.finditer(LETTER, s)]
    pairs = [(a, b) for a in m for b in m if a[0] < b[0] and a[1] != b[1]]
    if not pairs:
        return None
    (i, a), (j, b) = rnd.choice(pairs)
    return s[:i] + b + s[i + 1 : j] + a + s[j + 1 :]


def group(s, i):
    """The end of the group that begins at `i`."""
    depth = 0
    for k in range(i, len(s)):
        depth += (s[k] == "{") - (s[k] == "}")
        if depth == 0:
            return k + 1
    return len(s)


def turned(s, rnd):
    """A fraction upside down."""
    at = [m.end() for m in re.finditer(r"\\t?frac(?=\{)", s)]
    if not at:
        return None
    i = rnd.choice(at)
    j = group(s, i)
    k = group(s, j)
    return s[:i] + s[j:k] + s[i:j] + s[k:]


def neighbours(s, rnd):
    """Two terms around a sign change places: a-b, b-a."""
    return one(s, r"\b([a-zA-Z])([+\-/=<])([a-zA-Z])\b", lambda m: m[3] + m[2] + m[1], rnd)


def to(pattern, new):
    return lambda s, r: one(s, pattern, new, r)


KINDS = {
    "letters swapped": swapped,
    "letters swapped again": swapped,
    "terms swapped": neighbours,
    "fraction turned": turned,
    "index to power": to(r"_(?=[{\w\\])", lambda m: "^"),
    "power to index": to(r"\^(?=[{\w\\])", lambda m: "_"),
    "another digit": to(r"\d", lambda m: str((int(m[0]) + 1) % 10)),
    "another letter": to(LETTER, lambda m: "u" if m[0] != "u" else "v"),
    "letter lost": to(LETTER, lambda m: ""),
    "letter twice": to(LETTER, lambda m: m[0] * 2),
    "minus to plus": to(r"-", lambda m: "+"),
    "plus to minus": to(r"\+", lambda m: "-"),
    "equal lost its sign": to(r"=", lambda m: r"\equiv "),
    "less": to(r"\\le(?![a-z])", lambda m: "<"),
    "comma lost": to(r"(?<!\\),(?=.)", lambda m: " "),
    "capital": to(LETTER, lambda m: m[0].swapcase()),
    "bracket behind": lambda s, r: s + r"\quad(",
    "bracket before": lambda s, r: ")" + s,
    "number behind": lambda s, r: s + r"\quad(4)",
    "bar over": to(LETTER, lambda m: r"\bar{" + m[0] + "}"),
    "hat lost": to(r"\\(hat|bar|dot|tilde|ddot)\{", lambda m: "{"),
    "root lost": to(r"\\sqrt\{", lambda m: "{"),
    "limit lost": to(r"(?<=\\sum)_\{[^{}]*\}", lambda m: ""),
    "a to alpha": to(r"(?<![\\a-zA-Z{])a(?![a-zA-Z])", lambda m: r"\alpha "),
    "v to nu": to(r"(?<![\\a-zA-Z{])v(?![a-zA-Z])", lambda m: r"\nu "),
    "w to omega": to(r"\\omega(?![a-z])", lambda m: "w"),
    **style.KINDS,
}


def whole(rows):
    text = " \\\\ ".join(rows)
    lines = "&" in text and "\\begin" not in text or len(rows) > 1
    return f"\\begin{{aligned}}{text}\\end{{aligned}}" if lines else text


def main():
    truth = json.loads((Path(sys.argv[1]) / "truth.json").read_text(encoding="utf-8"))
    out, n = [], 0
    for name, known in truth.items():
        for i, e in enumerate(known):
            right = whole(e["latex"])
            same = loose(signs_only(right))
            of = [["right", right]]
            for k, (kind, f) in enumerate(KINDS.items()):
                t = f(right, random.Random(1000 * i + k))
                if not t or t == right:
                    continue
                signs = signs_only(t)
                if signs and (kind in style.KINDS or loose(signs) != same):
                    of.append([kind, t])
            n += len(of) - 1
            b = e["at"][0]
            x, y = (b["box"][0] + b["box"][2]) / 2, (b["box"][1] + b["box"][3]) / 2
            out.append({"name": name, "number": e["number"], "page": b["page"], "x": x, "y": y, "latex": of})
    Path(sys.argv[2]).write_text(json.dumps(out, ensure_ascii=False), encoding="utf-8")
    print(len(out), "equations,", n, "faults")
    close()


if __name__ == "__main__":
    main()
