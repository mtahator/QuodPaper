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

## In the app: two sizes, and what is sure

The rule is now part of the app, in Rust (ADR-019). It gave the same verdict as the Python rule for 1,840 of 1,840 saved readings. 442 printed equations were read at two sizes; for 308 of them the right LaTeX is known.

| Read at | Right (of 308) | Sure (of 442) | Seconds for one equation |
|---|---|---|---|
| 0.55 of the size used before | 130 | 65 | 5.4 |
| the size used before | 90 | 35 | 6 |
| both, stop at the first sure one | 150 have one right reading | **70** | 11.4 when none is sure |

- **No wrong reading was called sure.** Of the 70, 44 have a known answer and all 44 are right; the other 26 were compared by eye and are right too.
- The smaller picture is read first. The third size (0.4) was not measured with the finished rule.
- **When nothing is sure**, the reading nearest to the characters of the PDF is shown, marked *Compare with the page*. In 106 cases one of the two readings was right without being proven; this choice found it 103 times. Always taking the smaller picture would have found 89, always the larger one 66.
- **Repairing LaTeX that cannot be drawn** (missing braces, brackets without a partner) makes about half of it drawable: 94 of 206 readings. It seldom makes it right: 6 of 68. So it is a help for the reader and for the next step, not a gain in right readings.
- One line may now take 20 seconds instead of 5: the old limit cut one long line in eight.
- The app's window draws a formula in about 0.06 seconds. For 40 of 40 readings the check came out the same with its drawings as with those of the spike.

## In the app: a picture model for the rest

When the rule is not satisfied and the reader has chosen a picture model for equations, the card offers *Check with …*. The loop of `harness.py` is now in Rust: small edits, a second blind reader, and its own rule for when to stop. The rule then judges the result again; the word of the model alone never makes a reading sure.

Measured with the app's own code and a real picture model, on two older sets of made-up equations. The model saw these sets while the loop was developed, so the numbers are a little kind.

| | Ordinary (60) | Hard (51) |
|---|---|---|
| Right before (best reading of the app) | 36 | 22 |
| Right after | **52** | **40** |
| Sure without the model | 14 | 4 |
| Sure after the model | 24 | 6 |
| Sure but wrong | **0** | **0** |
| Sent to the model | 46 | 47 |
| Tokens for one sent equation | 5,300 | 8,700 |
| Seconds for one sent equation | 12 | 22 |

- **The model also does harm:** 6 right readings became wrong (3 in each set), and none of them is marked sure. That is why the card says *Compare with the page* and shows the picture of the page after the model, too.
- The Python loop had 54 of 60 and 43 of 51 on these sets, in other runs. The app is a little lower; one run each cannot tell whether that is chance.
- An equation is paid for once: the result is kept with the paper, and a proven equation is never sent.

## In the real app

`e2e/equations.mjs` runs the reader on a copy of the data, with a published paper and a stand-in for the picture model: 11 of 11 checks pass. On two pages it called 7 of 13 equations sure; compared with the page by eye, all 7 are right. One wrong reading (a `7` read as `τ`) was marked *Compare with the page*. An easy equation took 1 to 7 seconds, a long one up to 20.

The run found one fault, now repaired: after the page was loaded again, one question that the old page had left open could switch off the check until the next start.

## Whole papers in the real app

The sets above hold chosen equations. This test takes whole published papers and every equation the app itself finds in them, easy ones too. The code was frozen (commit `efd8178`) and nothing was changed during or after the test. The release build ran in its own window on a copy of the data, with a real picture model.

Five papers were chosen by field and layout before any reading was seen. In two of them the app found no equation at all. They stay in the result, and two more papers were added, again by field and before any reading. None of the seven was used to tune the rule or the loop. All were judged by eye against the print, letter style included, by one judge.

| Paper (arXiv) | Field, layout | Found | Taken | Whole equation in the box | Right before | Right after | Sure without the model | Sure after |
|---|---|---|---|---|---|---|---|---|
| 1601.02947 | building control, two columns | 0 | 0 | – | – | – | – | – |
| 2302.00725 | learning control, two columns | 13 | 13 | 3 | 3 | 3 | 0 | 0 |
| 2203.09346 | numerical analysis, one column | 44 | 40 (random) | 17 | 3 | 6 | 0 | 1 |
| 2112.12067 | statistics, one column | 0 | 0 | – | – | – | – | – |
| 2304.11247 | quantum computing and flow, two columns | 7 | 7 | 6 | 1 | 1 | 1 | 0 |
| **The five** | | **64** | **60** | **26** | **7** | **10** | **1** | **1** |
| 2601.05155 (added) | astrophysics thesis, one column | 117 | 40 (random) | 31 | 9 | 14 | 1 | 0 |
| 2305.08757 (added) | machine learning, one column | 3 | 3 | 3 | 3 | 3 | 1 | 0 |
| **All seven** | | **184** | **103** | **60** | **19** | **27** | **3** | **1** |

"Right" counts only boxes that hold a whole equation and nothing else. "Sure after" counts only new ones.

- **No wrong reading was called sure**: 4 of 4 are right. Four is few, so this shows little about how safe the mark is. It mostly shows that the mark is rare: 3 of 103 without the model.
- **Finding the equation is now the largest problem, not reading it.** Of 103 boxes, 60 held a whole equation. 36 cut a part off, or took in a line of text or another equation cut in half. 7 were no equation at all (all in 2302.00725: plain text, or a place outside the page).
- **The model helped a little**: 19 to 27 of the 60 whole ones. No fully right reading of a whole equation was spoiled. Two right readings of cut-off pieces were, and one reading with only a wrong letter style got a wrong subscript.
- Of the 33 whole equations still not right, 19 have every symbol right and only a wrong letter style (script, bold, upright). In 14 a symbol, a mark or a part is wrong or missing.

| | Sent | Tokens for the paper | First reading, seconds (median, slowest) | Model step, seconds (median, slowest) |
|---|---|---|---|---|
| 2302.00725 | 13 | 102,000 | 11, 41 | 17, 99 |
| 2203.09346 | 40 | 510,000 | 19, 74 | 21, 105 |
| 2304.11247 | 6 | 46,000 | 1.5, 3.6 | 7, 33 |
| 2601.05155 | 39 | 453,000 | 19, 112 | 19, 89 |
| 2305.08757 | 2 | 7,000 | 3.5, 8.4 | 10, 12 |
| All | 100 | 1,117,000 | 14, 112 | 18, 105 |

The window stayed usable: its longest pause was 0.43 seconds. Consent was asked once for each paper, and only equation questions went to the server.

### Equations the app misses

Counted apart from the table. The page model was not installed in this test, so the app looked for equations in the text of the PDF alone.

- **Equations without a printed number are not looked for.** 2112.12067 prints none, so all its equations are missed.
- **Numbers with a letter, such as (A.1), are not known.** This loses 54 of the 112 numbered equations of 2203.09346 and 35 in the thesis.
- **1601.02947** has ten numbered equations and none was found. The characters of its equations are stored under wrong codes in the PDF; this is the likely cause, but it was not traced.
- Some numbered equations in the main text are missed as well: 5 in 2203.09346, 1 in 2302.00725 and about 20 in the thesis.

### Main kinds of error left

- Script, bold and upright letters lost. The model often answers that there is nothing to correct.
- Arrows over letters read as bars or half arrows; italic `v` read as Greek `ν`.
- Long equations of several lines: no reading at first, and sometimes a part lost after the model.
- Large braces for cases, and limits under `max`.

### Limits of this test

- 22 of the 100 were sent with the app's own command and not by a click, because the test script did not find the button on the card. In 21 of them there was no first reading. The code shows the button there too, but this was not seen in the window.
- One run each. Another run of the model may differ by a few.

## Limits

- Scans and papers whose fonts have no telling names are never sure.
- Many right readings are not called sure: about two of three right ones are only *Compare with the page*.
- "No wrong one was called sure" is a count on these sets, not a proof for every paper.
- The check needs the window of the app. Without one, nothing is sure.
