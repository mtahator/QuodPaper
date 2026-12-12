# Review 2026-12-12 — references, citations, mentions and boxes, measured

Plan: `docs/design/plan-2026-12-12-m6-m8.md`, Stage A. This file records the golden set, how it
was made, and the score after each step.

## The golden set

Four open-access papers (CC BY 4.0), one per citation style, listed in `fixtures/papers.toml`:

| Paper | Style | Entries | Citation links | Mentions (found / elsewhere) | Boxes |
|---|---|---|---|---|---|
| arXiv 2510.08338v3 | numeric `[n]`, ranges | 21 | 60 | 46 / 0 | 36 |
| Nature Communications 11:5946 | superscript numbers | 54 | 79 | 8 / 7 | 4 |
| GCB Bioenergy 15:154 | author–year, the PDF's own links, side strip | 39 | 51 | 6 / 13 | 5 |
| J. Cleaner Production 421:138487 | author–year, year suffixes, corporate authors | 86 | 124 | 14 / 0 | 9 |

"Elsewhere" are mentions of supplementary figures and tables ("Figure S7", "Supplementary
Data 3"), which are not in the PDF.

How the labels were made (`fixtures/golden/intel/*.toml`): drafted with PyMuPDF, a different PDF
library from the engine's, by rules written for each style (hanging indents, numbered lines,
raised small digits, author–year groups split per citation, captions in bold); then every page
with a box was drawn and looked at, and the wrong ones were fixed by hand (three Nature boxes,
GCB Table 1, two arXiv figures). One GCB citation runs across the Figure 1 caption and a page
break; it is entered by hand. Wiley and ScienceDirect refuse scripted downloads, so those two
files are copied by hand (`manual = true` in the fixture list; the hash is checked).

Measures (`engines/document/facade/tests/intel_score.rs`):
- **references** — an engine entry counts when it starts like a labelled one (letters and digits
  only, first 24); precision falls for junk entries.
- **markers** — every (page, entry) link of every citation marker, as a multiset.
- **mentions** — every (page, target label) of figure, table and equation mentions; a mention
  whose target is a caption or nothing counts as found and wrong.
- **objects** — figure and table boxes with IoU ≥ 0.85; precision falls for logos, banners and
  split panels.

Run: `EP_MODELS_DIR=<page models> cargo xtask intel-score` (writes `target/intel-score.json`).

## Baseline (2026-12-12, before Stage A, layout model on)

| Measure | Precision | Recall | F1 |
|---|---|---|---|
| references | 92.6 % | 99.5 % | 95.9 % |
| markers → entries | 97.7 % | 54.5 % | 69.9 % |
| mentions → targets | 73.5 % | 67.6 % | 70.4 % |
| figure/table boxes | 41.8 % | 85.2 % | 56.1 % |

By paper (F1): arXiv references 100, markers 100, mentions 66.7, boxes 58.5 · GCB 93.8, 90.5,
47.1, 25.0 · JCLePro 93.5, 70.1, 90.3, 85.7 · Nature Communications 100, **0** (superscripts),
72.7, 46.2.

What the numbers say, and the step that answers each:
- Junk entries (GCB "Supporting information" and the download strip, JCLePro running header):
  A1, A2.
- Superscript citations not read at all; author–year groups with "2021a, b", corporate authors
  and second authors mismatched: A3.
- Ranges and lists open only the first figure; supplementary mentions point at nothing or a
  caption: A4, A4b.
- Logos, banners and split panels counted as figures; GCB Table 1 has no box: A1, A5.
