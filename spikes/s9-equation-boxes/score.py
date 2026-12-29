"""Compare the finder's equations with the known ones.

    python score.py <dir of make.py> <boxes.json> [--list]

`boxes.json` is written by `engines/document/facade/tests/equation_boxes.rs`. For every equation:

  whole    one box holds all of it and nothing else (a printed number may be in the box or not)
  cut      its best box leaves some of it out
  joined   its box also holds other text: another equation, a line of prose
  missing  no box

and for boxes: `extra` holds no displayed equation at all. `number` counts whole ones whose number
was read right (or rightly not given).
"""

import json
import sys
from collections import Counter
from pathlib import Path

import fitz


def inter(a, b):
    w, h = min(a[2], b[2]) - max(a[0], b[0]), min(a[3], b[3]) - max(a[1], b[1])
    return max(0, w) * max(0, h)


def area(r):
    return max(0, r[2] - r[0]) * max(0, r[3] - r[1])


def grown(r, by):
    return [r[0] - by, r[1] - by, r[2] + by, r[3] + by]


def words(pdf):
    """The centre of every letter of every page."""
    with fitz.open(pdf) as d:
        return [
            [((c["bbox"][0] + c["bbox"][2]) / 2, c["origin"][1] - 0.25 * s["size"], c["c"])
             for b in p.get_text("rawdict")["blocks"] for l in b.get("lines", []) for s in l["spans"] for c in s["chars"] if c["c"].strip()]
            for p in d
        ]


def inside(r, x, y):
    return r[0] <= x <= r[2] and r[1] <= y <= r[3]


def score(name, truth, got, letters):
    """[(equation, verdict, number right)] and the boxes that hold no equation."""
    boxes = []
    for page in got["pages"]:
        for o in page["objects"]:
            if o["kind"] == "equation":
                r = o["rect"]
                boxes.append({"page": page["page"], "r": [r["x0"], r["y0"], r["x1"], r["y1"]], "number": o.get("number"), "id": o["id"], "used": False})
    out = []
    for t in truth:
        parts, number_ok, notes = [], False, []
        for at in t["at"]:
            here = [b for b in boxes if b["page"] == at["page"] and inter(b["r"], at["box"]) > 0.15 * min(area(at["box"]), area(b["r"]))]
            for b in here:
                b["used"] = True
            if not here:
                parts.append("missing")
                continue
            b = max(here, key=lambda b: inter(b["r"], at["box"]))
            # Two points: less than the thinnest sign, more than what rounding does.
            r, e, n = grown(b["r"], 2), at["box"], at.get("number_box")
            # Letters in the finder's box that are not of this equation or its number.
            other = [c for x, y, c in letters[at["page"] - 1] if inside(b["r"], x, y) and not inside(grown(e, 2), x, y) and not (n and inside(grown(n, 2), x, y))]
            cut = r[0] > e[0] or r[1] > e[1] or r[2] < e[2] or r[3] < e[3]
            notes.append({"box": b["r"], "true": e, "other": "".join(other)[:30]})
            parts.append("cut" if cut else "joined" if other else "whole")
            t["read"] = b["number"]
            number_ok |= (b["number"] or None) == t["number"]
        verdict = "whole"
        for v in ("missing", "cut", "joined"):
            if v in parts:
                verdict = "cut" if v == "missing" and len(set(parts)) > 1 else v
                break
        out.append((t, verdict, number_ok, notes))
    return out, [b for b in boxes if not b["used"]]


def main():
    folder, got = Path(sys.argv[1]), json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
    truth = json.loads((folder / "truth.json").read_text(encoding="utf-8"))
    total, extra_all, tags, numbers = Counter(), 0, {}, 0
    print(f"{'document':<18}{'equations':>10}{'whole':>7}{'cut':>6}{'joined':>8}{'missing':>9}{'number':>8}{'extra':>7}{'s/page':>8}")
    for name, eqs in truth.items():
        rows, extra = score(name, eqs, got[name], words(folder / f"{name}.pdf"))
        c = Counter(v for _, v, _, _ in rows)
        n = sum(ok for _, v, ok, _ in rows if v == "whole")
        print(f"{name:<18}{len(eqs):>10}{c['whole']:>7}{c['cut']:>6}{c['joined']:>8}{c['missing']:>9}{n:>8}{len(extra):>7}{got[name]['seconds'] / len(got[name]['pages']):>8.2f}")
        total += c
        numbers += n
        extra_all += len(extra)
        for t, v, _, _ in rows:
            for tag in t["tags"] or ["simple"]:
                tags.setdefault(tag, Counter())[v] += 1
        if "--list" in sys.argv:
            for t, v, ok, notes in rows:
                if v != "whole" or not ok:
                    print(f"   {v:<8}{'' if ok else 'number '}({t['number']} read {t.get('read')}) {' | '.join(t['latex'])[:60]}")
                    if v != "whole":
                        for note in notes:
                            print("        ", [round(x) for x in note["box"]], "true", [round(x) for x in note["true"]], ascii(note["other"]))
            for b in extra:
                print("   extra", b["page"], [round(v) for v in b["r"]], b["number"])
    every = sum(total.values())
    print(f"{'all':<18}{every:>10}{total['whole']:>7}{total['cut']:>6}{total['joined']:>8}{total['missing']:>9}{numbers:>8}{extra_all:>7}")
    print("\nwhole by kind: " + ", ".join(f"{k} {c['whole']}/{sum(c.values())}" for k, c in sorted(tags.items())))


if __name__ == "__main__":
    main()
