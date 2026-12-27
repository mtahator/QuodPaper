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
