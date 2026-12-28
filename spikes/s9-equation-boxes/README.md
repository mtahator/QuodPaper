# Spike P0.S9 — Equation boxes

**Question:** does the app find every displayed equation of a paper, whole, alone and with its printed number? A box that cuts an equation or joins two spoils everything after it: the reading, the check and the connections.

**Test code, not part of the app.**

## Method

Published papers have no list of their equations to compare with. So the documents are made up: LaTeX with invented prose, whose source says what is on every page. Each document is built twice from one source. Only the values of the colours differ, so both have the same layout. In the coloured one every equation and every number has a colour of its own, and its pixels give the right box. The app gets the black one.

There are two sets, with other layouts, fonts and equations. The finder is mended with set 1. Set 2 is run once, after the code is frozen.

- **whole**: one box holds the equation and nothing else (its number may be in the box)
- **cut**, **joined**, **missing**: a part is outside, something else is inside, or there is no box
- **extra**: a box where there is no displayed equation

## Files

| File | Does |
|---|---|
| `set1.py`, `set2.py` | The documents |
| `set3.py` | The same in the letters of newtx, and Greek capitals; for the check of the LaTeX only |
| `make.py` | Builds them and writes `truth.json` |
| `score.py` | Boxes and numbers against the truth |
| `readings.py` | The LaTeX the app reads, and its *Sure* mark, against the truth |
| `faults.py` | Puts one fault into the right LaTeX of every equation, in about 35 ways: none may be *Sure* |

The boxes come from `engines/document/facade/tests/equation_boxes.rs`, which runs the document engine over a folder of PDFs.

## Reproduce

Python 3.13 with `pymupdf`; a LaTeX that is there already. Nothing is installed or downloaded. `readings.py` and `faults.py` also need what `../s8-equation-loop` needs.

```
python make.py set1 out/set1
EP_BOXES_IN=out/set1 EP_BOXES_OUT=out/set1/text.json cargo test -p ep-document --test equation_boxes -- --ignored
python score.py out/set1 out/set1/text.json --list
```

With `EP_MODELS_DIR` set to a folder with the page model, the same test measures the finder with it.
