"""Judge the readings of the app against the known LaTeX.

    python readings.py <dir of make.py> <readings.json> [--list]

`readings.json`: `{ "<document>.pdf": { "list": [{ page, rect, latex, check, doubtful }] } }`, as
`document.objects` and `document.equation` answer. Right: the same signs in the same places, as in
`../s8-equation-loop/score.py`; letter style, spacing and a trailing stop do not count.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "s8-equation-loop"))
from draw import close  # noqa: E402
from score import right  # noqa: E402


def cover(r, b):
    w = min(r["x1"], b[2]) - max(r["x0"], b[0])
    h = min(r["y1"], b[3]) - max(r["y0"], b[1])
    return max(0, w) * max(0, h) / ((b[2] - b[0]) * (b[3] - b[1]))


def main():
    folder, listed = Path(sys.argv[1]), "--list" in sys.argv
    got = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
    truth = json.loads((folder / "truth.json").read_text(encoding="utf-8"))
    n = dict.fromkeys(["equations", "read", "right", "sure", "right, not sure", "wrong, sure", "doubtful"], 0)
    for name, known in truth.items():
        found = got[name + ".pdf"]["list"]
        for e in known:
            n["equations"] += 1
            at = e["at"][0]
            best = max(
                (f for f in found if f["page"] == at["page"]),
                key=lambda f: cover(f["rect"], at["box"]),
                default=None,
            )
            if not best or cover(best["rect"], at["box"]) < 0.5 or not best["latex"]:
                if listed:
                    print("unread  ", name, e["number"], e["latex"][0])
                continue
            rows = " \\\\ ".join(e["latex"])
            want = f"\\begin{{aligned}}{rows}\\end{{aligned}}" if "&" in rows and "\\begin" not in rows or len(e["latex"]) > 1 else rows
            ok, sure = right(best["latex"], want), best["check"] == "sure"
            n["read"] += 1
            n["right"] += ok
            n["sure"] += sure
            n["doubtful"] += best["doubtful"]
            n["right, not sure"] += ok and not sure
            n["wrong, sure"] += sure and not ok
            if listed and (ok != sure or not ok):
                print("SURE BUT WRONG" if sure else "not sure" if ok else "wrong   ", name, e["number"])
                print("      known", want)
                print("      read ", best["latex"])
    print(", ".join(f"{k} {v}" for k, v in n.items()))
    close()


if __name__ == "__main__":
    main()
