# Exactly right = the same signs in the same places; letter style, spacing and a trailing stop do not count
import json
import sys

from draw import close, draw, loose


def right(a, b):
    x, y = loose(draw(a)[2]) if a.strip() else "", loose(draw(b)[2])
    return bool(x) and x == y


if __name__ == "__main__":
    R = json.load(open(sys.argv[1], encoding="utf8"))
    for k in sys.argv[2:]:
        b = [r["name"] for r in R if not right(r[k], r["want"])]
        print(k, "right", len(R) - len(b), "of", len(R), b)
    close()
