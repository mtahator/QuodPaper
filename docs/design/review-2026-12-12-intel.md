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

## After A1–A5 (2026-12-13, layout model on)

| Measure | Precision | Recall | F1 | Baseline F1 |
|---|---|---|---|---|
| references | 99.5 % | 100 % | 99.8 % | 95.9 % |
| markers → entries | 97.7 % | 96.5 % | 97.1 % | 69.9 % |
| mentions → targets | 100 % | 100 % | 100 % | 70.4 % |
| mentions of what is not in the PDF | 100 % | 100 % | 100 % | — |
| figure/table boxes | 88.9 % | 88.9 % | 88.9 % | 56.1 % |

By paper (F1, references / markers / mentions / boxes): arXiv 100, 99.2, 100, 86.1 · GCB 100,
94.0, 100, 100 · JCLePro 99.4, 96.4, 100, 100 · Nature Communications 100, 98.7, 100, 75.0.

What made the difference:
- A1 page furniture: running heads, page numbers, the Wiley download strip and print notes are
  left out of references, headings and passages.
- A2: the list stops at end matter; year letters and organisation names ("EC", "Skogsstyrelsen");
  a DOI broken over two lines is joined; a line the text split in two no longer starts an entry.
- A3: superscript numbers from character boxes; author–year groups split per citation; names
  compared without accents; the PDF's own links fix a guess between two entries of one name.
- A4: every number of a mention is a target, with its panel; "Figs" without a dot; supplementary
  numbers say they are not in the PDF; a caption's own label is not a mention (also Nature's
  "Fig. 1 Title" and Elsevier's label alone on its line).
- A5: pictures of one figure join it (`parts`, panel letters); logos and running-head pictures are
  furniture; a table the model did not box is taken from the rows under its caption.

Two labels were wrong and are fixed: the arXiv mention "Figs. 2B, 3, 6B, 3, and 13–16" had lost
"13–16"; the GCB Figure 1 box took in the running-head picture.

Left: five boxes that are right but drawn a little tighter than the labels (overlap 0.83–0.85),
arXiv Figure 5 joined with the text box beside it, Nature Table 1 without its notes; one
continuation line at a JCLePro column top ("et al., 2018. …"); markers whose citation runs across
a page break or a figure caption.

## The language model's review (A6, 2026-12-13, Qwen3-4B-Instruct-2507 Q4_K_M)

`EP_MODELS_DIR=… EP_LLM_DIR=… cargo xtask intel-score --review` scores the papers, has the model
review each one (`understanding.review_links`, kept in `target/intel-review-cache`), scores them
again with its corrections and compares.

| | without review P / R | with review P / R |
|---|---|---|
| references | 99.5 / 100 | 99.5 / 100 |
| markers | 97.7 / 96.5 | 97.7 / 96.5 |
| mentions | 100 / 100 | 100 / 100 |

Time of the review (CPU, after preparation): arXiv 28 pages 21 s (5 entries read), GCB 12 pages
40 s, JCLePro 11 pages 63 s (1 link marked unsure, 2 entries read), NatComm 9 pages 6 s.

What the first runs showed, and what was changed:

- Asked about every author–year link, the model doubted right ones (30 of 65 in JCLePro, e.g.
  "(EC, 2021b)" → "EC, 2021b") and mixed up the items of a batch in its reasons. Now only what the
  rules doubt is asked: an entry that does not fit the name and year at the marker, or a link
  chosen among several (confidence under 0.7).
- A change it confirmed twice was still wrong once: "2019" in "(Baker et al., 2019; Bastin et
  al., 2019)" was looked up by its words and found at Baker's. Markers are now found by their box,
  and a change is kept only when the new entry fits the words at the marker and the old one does
  not (or the rules were unsure).
- Finding missed citations offered the reference list itself (20 wrong links in GCB), and in a
  paper that cites by number a data source "FAOSTAT (2019)". Sentences in the reference list and
  words that are an entry's are no longer offered, and papers citing by number are not searched.

The review is now safe (nothing got worse) but, with this model, does not raise the scores: the
rules already find 97.7 % / 96.5 %, and what is left are markers missing from groups the rules
found (GCB page 3) that the find step does not look at, since their sentence has a marker. A
larger model or finding inside groups would be the next step; the review stays on by default
because it only touches doubted links.
