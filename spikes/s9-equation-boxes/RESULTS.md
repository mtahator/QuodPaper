# P0.S9 — Results

2026-12-27, on the laptop of the other spikes (CPU). "Before" is commit `c98acf0`, "after" is version 0.3.1. Set 1 was used to mend the finder and the rule. Set 2 was run once, after the code was frozen.

## Boxes

| | Set 1, 90 equations: before | after | Set 2, 68 equations: before | after |
|---|---|---|---|---|
| **Without the page model:** whole | 22 | **89** | 27 | **65** |
| cut, joined | 2, 19 | 0, 1 | 0, 7 | 0, 1 |
| missing | 47 | 0 | 34 | 2 |
| printed number right | 22 | 89 | 27 | 65 |
| **With the page model:** whole | 88 | 89 | 67 | 67 |
| joined | 2 | 1 | 1 | 1 |
| printed number right | 67 | **89** | 48 | **67** |

There was no box where there is no equation, before or after. The finder from the text takes about 0.05 s a page, the page model 1 to 2 s.

So the page model already found the equations whole; what it lacked were the numbers. Without it more than half of the equations were missing, and now nearly all are found. The most frequent causes: numbers at the left or in forms such as `(A.1)`, `(S2)` and `(3a)`; equations without a number; equations as wide as their column, taken for text; and two equations close together, taken for one.

## Readings

No picture model, and the finder from the text alone.

| | Set 1: before | after | Set 2: before | after |
|---|---|---|---|---|
| read | 40 | 90 | 27 | 66 |
| right | 20 | 75 | 20 | 59 |
| *Sure* | 11 | **66** | 16 | **50** |
| ***Sure* and wrong** | 0 | **0** | 0 | **0** |

One fault made equations unread at random: the time limit of the formula model also counted the time an equation waited for its turn, and what was cut off was kept as the result. It is in the released versions too.

While the rule was being mended, one wrong reading of set 1 was called *Sure* (it ended in the bracket of the equation number). The cause is gone, and a bracket without its partner is now a fault.

## Wrong LaTeX against the rule

`faults.py` puts one fault into the right LaTeX of each equation: a letter changed or left out, an index raised, letters exchanged, a fraction turned over, a letter style changed, and so on.

| | Set 1 | Set 2 |
|---|---|---|
| faults tried | 1,603 | 1,111 |
| called *Sure* | **0** | **0** |
| right LaTeX that is called *Sure* | 76 of 90 | 56 of 65 |

At first 13 of the 1,603 passed. In all of them two signs had changed places (`3/2` for `2/3`), so every sign was right, and the picture of one digit is too much like that of another. The rule now also asks whether two parts would fit better in each other's place. For right LaTeX this measure is 0.13 at most, for exchanged signs 0.40 at least; the limit is 0.25.

### Again with the letters of newtx (2026-12-28)

The rule now knows the fonts of newtx. The documents of both sets were set in them (`set3.py`), and all sets were tried again in the app. Set 2 has three more equations than in the table above.

| | Set 1 | Set 2 | Set 3 (newtx) |
|---|---|---|---|
| faults tried | 1,603 | 1,170 | 2,666 |
| called *Sure* | **0** | **0** | **0** |
| right LaTeX that is called *Sure* | 77 of 90 | 58 of 68 | 105 of 155 |

At first 3 of the 2,666 passed: `f(t)` read as `t(f)`, and *b* and *h* in each other's place, tried twice. These letters are too much alike in Times and in KaTeX's font for the picture to tell. The first of them did not need the new fonts, so versions before this could make the mistake too. The rule now compares the order of the letters and digits with the order in which the PDF writes them. No right LaTeX lost its *Sure* by this.

## Why right readings were not *Sure* (set 1)

| Cause | Before | After |
|---|---|---|
| fewer than 8 signs: "too short to tell" | about 14 | 0; three signs are enough when all agree |
| a part of the picture has no partner: ink of the row above, the bars of `=`, the dot of *j*, small fractions | about 14 | 2 |
| roots, which TeX's font of tall signs holds as letters | 4 | 0 |
| others: tall brackets, a font that does not tell its style, a reading that is right in another form | 6 | 7 |

## Published papers

Seven papers, also used while the finder was mended. Nobody has listed their equations, so these are counts and not scores.

| Paper (arXiv) | From the text alone: before → after | With the page model: before → after | With a number: before → after | Doubtful |
|---|---|---|---|---|
| 1601.02947 | 0 → 2 | 19 → 18 | 0 → 0 | 16 (its font does not say which signs it holds) |
| 2112.12067 | 0 → 15 (3 are program code) | 14 → 12 | 0 → 0 | 0 |
| 2203.09346 | 44 → 119 | 120 → 115 | 60 → 113 | 4 |
| 2302.00725 | 13 → 11 (4 are lines of an algorithm) | 11 → 7 | 7 → 7 | 0 |
| 2304.11247 | 7 → 7 | 7 → 7 | 7 → 7 | 0 |
| 2305.08757 | 3 → 6 | 5 → 4 | 3 → 3 | 0 |
| 2601.05155 | 117 → 346 | 404 → 375 | 186 → 212 | 58 |

- With the page model there are fewer, because rows of one equation are now one, and program code and text that lies outside the page are none.
- A sheet of the doubtful boxes was looked at: most held one row of a longer equation, cut its lower edge, or were a heading.
- Tables, figures and captions did not change in any of the seven, with or without the page model. Two equations are no longer taken for headings.
- **Readings of five of them** (147 equations): 132 were read, 7 are *Sure*, and all 7 are right, compared with the page by eye. *Sure* stays rare on published papers. Most readings there are really wrong (a letter that is not bold, an index at the wrong place), and long equations and those with double bars or wide accents are seldom read right.

## What this does not show

- The made-up papers are built with LaTeX. Papers made with Word, scans and fonts without names are not in the sets.
- Both sets were written by the same hand. "None of 1,111" is a count on these sets, not a proof.
