# Prints the wrong answers of a run with the last steps
import json
import sys

from draw import close, draw, loose
from score import right

R = json.load(open(sys.argv[1], encoding="utf8"))
for r in R:
    ok = right(r["new"], r["want"])
    if ok and "-a" not in sys.argv:
        continue
    print("##", r["name"], "OK" if ok else "WRONG", r["h"]["end"], r["h"]["rounds"])
    print("  want", loose(draw(r["want"])[2])[:330])
    print("  new ", loose(draw(r["new"])[2])[:330])
    for l in r["h"]["log"][-4:]:
        print("   -", l["far"], l.get("did"), "|", l.get("said", "")[:260].replace("\n", " / "))
close()
