# Spike P0.S8 — Results: the equation loop

Date: 2026-12-27 · one run each unless noted · "right" means every sign, index and accent is right; letter style and spacing do not count

## Verdict: **useful, not finished** — far better than LaTeX-OCR alone, a little better than a fixed loop of three rounds, and it knows fairly well when it is right.

| Equations it had never seen | First set (84) | Second set (57) |
|---|---|---|
| LaTeX-OCR alone | 21 | 15 |
| Fixed loop, up to three rounds | 56 | 40 |
| This harness | 63 (version 1) | **44** (version 2) |
| This harness, picture only | 61 (version 1) | **45** (version 2) |

The second set has 42 equations from papers and 15 made-up ones. Version 2 was frozen before it saw them.
A gap of a few equations can be chance.

| Second set | With the characters of the PDF | Picture only |
|---|---|---|
| "Sure" and right | 40 of 43 | 32 of 38 |
| "Compare with the page" and right | 4 of 14 | 13 of 19 |
| Tokens for one equation | 4,800 | 3,400 |
| Written anew | 19 of 57 | 24 of 57 |

The fixed loop used about 2,900 tokens. One equation usually takes 15 to 18 seconds.

## What it still gets wrong

- **Small accents:** a wide hat and a wide tilde over a letter, or one over the other.
- **Letters that look alike:** ω and w, τ and T, ⊤ and T.
- **Indices of indices:** `x_{i_k}` is read as `x_{ik}`.
- **Odd print:** an index with no letter before it, or a small plus that looks like a plus on the line. The model tends to "repair" these.
- **A first reading that lost a part:** a missing second line of a `cases` block was not noticed.

Most of these are mistakes of seeing. More rounds do not help, because the second reader is the same model and makes the same mistake.

## Findings

1. Small edits keep the right parts. In one of 57 equations a right first reading was spoiled.
2. The characters of the PDF did not raise the score, but they make the "sure" mark more reliable.
3. "Same" from one look is weak evidence. A second reading made without our LaTeX is much stronger.
4. Programs that ran at the same time rewrote the same KaTeX page, so one of them could open an empty page and count right answers as wrong. The page is now written once, and scoring needs no picture any more. Twelve scorings, four at a time, gave the same result.

## Version 3: brackets, and pictures of the parts

**Brackets.** An edit may now remove one half of `\left … \right`; the loop then goes on with plain brackets. The two equations with odd brackets now have the right brackets in three of three runs. One of them is fully right; the other still has a wrong index.

**Pictures of the parts.** Question: does the model see more when it also gets a picture of every part of the formula? A program cuts the print into parts (a letter stays with its accent and indices), finds the same part in our drawing, and puts the pairs on one numbered sheet. The whole picture always stays.

| Picture only | 104 known equations | 51 new equations | Tokens, new ones |
|---|---|---|---|
| Strips of equal width, as before | 79 and 80 | 32 and 37 | 6,500 to 6,800 |
| Strips and the doubtful parts | 78 | 40 and 37 | 6,300 to 12,000 |
| All parts, no strips | 72 | 33 | 10,200 |
| Only the doubtful parts, no strips | 67 | 26 | 13,400 |

Two numbers are two runs of the same code. LaTeX-OCR alone had 16 of the 51 right. The code was frozen before the new equations were read; 33 are from papers and 18 are made up.

| 51 new equations, with the characters of the PDF | Right | "Sure" and right |
|---|---|---|
| Strips, two runs | **43 and 43** | 37 of 44, 40 of 45 |
| Strips and the doubtful parts | 42 | 39 of 45 |

- Parts instead of strips are worse: the model loses the surroundings of a sign.
- Parts beside the strips give no gain that is larger than chance. They are not in this folder.
- A last look at the parts after the loop mended 3 equations and spoiled 3.
- The same code can differ by 5 equations of 51 from run to run. Smaller gaps say nothing.
- On this set the characters of the PDF helped: 43 against 32 and 37.

## Easy or hard: is the model needed at all?

Question: can a program without a language model tell that the LaTeX-OCR reading is already right? A wrong reading must not pass. Sending an easy equation to the model is no harm.

**The rule** (`gate.py`, about a quarter of a second). It keeps a reading only when all of this holds:

- The PDF has a text layer for the formula, and it is good enough to compare with. A scan always goes to the model.
- Letters, digits, points, accents and all other signs are the same as in the PDF. Only tall signs (brackets, sums, integrals) may differ, because fonts store them in pieces.
- The index levels agree with the character sizes.
- Every part of the print has a partner in the KaTeX drawing, at the same height and of a like shape.

The signs alone are not enough: `x^2` and `x_2` hold the same signs. A first rule without the heights let 68 of 104 such faults pass.

| Test | Result |
|---|---|
| 571 right answers with one small fault put in, from equations not used to set the rule | **0** let through |
| 127 new equations, 110 of them from 19 papers never used before | 33 kept, all with the right signs in the right places |

In at least two of the 33 a letter lost its style (a script K became a plain K). The rule did not see letter styles then; see the next section. The score still does not.

**The picture size matters more than expected.** LaTeX-OCR reads many short, simple equations better from a smaller picture. The app gives it 288 dpi.

| Right without any model | 288 dpi, as in the app | 0.55 of that size |
|---|---|---|
| 60 ordinary equations | 17 | **31** |
| 51 hard equations | 16 | 18 |
| 151 older equations | 40 | 31 |

No single size is best. So the picture is read at up to four sizes (0.55, 1, 0.7, 0.4), and the first reading that satisfies the rule is kept.

| With the characters of the PDF | Always the model | The rule first |
|---|---|---|
| 60 ordinary equations: right | 50 | **54** |
| … kept without the model | – | 25 |
| … tokens for one equation | 3,400 | **1,900** |
| 51 hard equations, two runs: right | 43 and 43 | 45 and 45 |
| … kept without the model | – | 8 |
| … tokens for one equation | 7,000 and 6,200 | 6,100 and 5,200 |

The last table puts the kept readings in place of the answers of runs that were already made. The check of the other signs was added after two wrong readings of the ordinary set had passed (`∀` read as `∨`, `[` as `⌊`), so that table is a little kind to the rule; the 127 new equations came after it.

Cost: one reading takes a few seconds on a laptop processor. Trying all sizes in vain took about 15 seconds in the test, with four programs running at once. The fourth size and the third gave little; two sizes may be enough.

## Letter style: script, bold, blackboard

The PDF names the font of every character. `style.py` turns the name into a style (upright, italic, bold, bold italic, script, blackboard, fraktur, sans, typewriter) and compares it, letter by letter and in order, with the LaTeX. The rule now also refuses a reading when:

- a letter has another style than in print, or its style moved to another place;
- the name of a font tells nothing (many PDFs from Word and some others): then nothing is proved;
- a letter has another shape: θ and ϑ, ρ and ϱ, ε and ϵ. For φ and ϕ the PDF is no help, because fonts name them both ways. There the print is compared with two drawings, one with each shape.

Set on the older equations, then frozen. The first unseen set showed one real hole: a big Σ lies in the PDF as a letter "X", and so a real X in the same formula was not checked. Tall signs are now left out by their font, and the rule was frozen again.

| Test after the last change, on equations not used to set it | Result |
|---|---|
| 325 style faults in 53 made-up equations, six font packages | **0** real ones let through. Two passed that draw the same as the print (`\bm 1` for `\mathbf 1`) |
| 157 style faults in 29 readings of published equations | **0** let through |
| The 33 readings of published equations that the older rule kept | 29 kept, all right with their letter styles. The 4 refused ones were really wrong |

What it costs: of 29 right readings that the older rule kept on the older sets, 23 are still kept. Most of the others had really lost a style, which the score does not count.

Not covered: bold brackets and operators, and an italic capital Greek letter counts as another style than the upright one.
