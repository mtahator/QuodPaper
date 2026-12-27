# Spike P0.S8 — Results: the equation loop

Date: 2026-12-27 · one run each · "right" means every sign, index and accent is right; letter style and spacing do not count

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
- **Odd print:** an index with no letter before it, or a bracket that is never closed. The model tends to "repair" these.
- **Changes at the end of a pair of brackets:** our LaTeX holds `\left … \right`, and removing one half cannot be drawn. The loop gets stuck.
- **A first reading that lost a part:** a missing second line of a `cases` block was not noticed.

Most of these are mistakes of seeing. More rounds do not help, because the second reader is the same model and makes the same mistake.

## Findings

1. Small edits keep the right parts. In one of 57 equations a right first reading was spoiled.
2. The characters of the PDF did not raise the score, but they make the "sure" mark more reliable.
3. "Same" from one look is weak evidence. A second reading made without our LaTeX is much stronger.
4. Score one file at a time: when many browsers draw at once, drawing fails and right answers count as wrong.
