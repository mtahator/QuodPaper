# Spike P0.S8 — Equation loop

**Question:** the formula model (LaTeX-OCR, ADR-015) often misreads hard equations. Can a cloud model that sees pictures correct its LaTeX, keep what is already right, and say when it is not sure? The renderer has to be light, because most users have no LaTeX on their computer.

**Test code, not part of the app.**

## Method

0. With `choose` on, a rule without a language model looks at the LaTeX-OCR reading first. When it can prove the reading, the model is not asked. See "Easy or hard" in `RESULTS.md`.
1. Free clean-up of the first LaTeX (empty fractions, odd nesting).
2. KaTeX draws our LaTeX.
3. The model sees the printed formula and our drawing. It answers `SAME` or a few small edits: the old piece and the new piece. Everything else stays as it was.
4. A second reader copies the print without seeing our LaTeX. Only the places where the two readings differ go back to the model.
5. When the PDF has a text layer, its characters and their sizes are extra evidence.
6. An edit is held back when it moves away from the evidence. It is accepted when the model repeats it. An edit that swaps a letter the PDF holds for one it does not hold is never accepted.
7. A bracket may stand alone, as in print: when an edit takes one half of `\left … \right`, the loop goes on with plain brackets.
8. A formula is written anew only when the first LaTeX cannot be drawn or is mostly wrong.
9. It stops by itself: the readings agree, it goes in a circle, or it is stuck. 12 rounds is only a safety limit.

The stop reasons `kept`, `agreed` and `counted` mean "sure". All others mean "compare with the page".

## Files

| File | Does |
|---|---|
| `harness.py` | The loop, the prompts and the command line |
| `gate.py`, `parts.py` | The rule that keeps a first reading; the parts of a picture and their partners |
| `web.py`, `draw.py` | Draw LaTeX with KaTeX in Edge; turn it into plain text for comparing |
| `style.py` | Letter styles (bold, script, blackboard …) from the font names in the PDF, and from our LaTeX |
| `faults.py` | Puts one small fault of letter style into a right answer and looks whether the rule lets it pass |
| `levels.py` | Index levels from the sizes of the characters in the PDF |
| `picture.py` | Trim a picture; tell how alike two are |
| `score.py`, `show.py` | Exact score; the wrong answers with their last steps |
| `cases.json`, `cases/` | 15 made-up equations: picture, right LaTeX, what LaTeX-OCR read, characters with their sizes and fonts |

The equations cut from published papers are not in the repository.

## Reproduce

Python 3.13 with `numpy`, `pillow`, `opencv-python-headless` and `playwright`; Windows with Edge. KaTeX 0.16: put the `dist` folder of the npm package `katex` here as `katex/`, or name it in `KATEX_DIR`.

Set `EP_BENCH_URL`, `EP_BENCH_MODEL` and `EP_BENCH_KEY` in the environment: an OpenAI-compatible server and a model that takes pictures. The pictures are sent to that server.

```
python harness.py cases.json out.json all
python harness.py cases.json out.json all "{\"use_text\":false}"   # picture only, as for a scan
python harness.py cases.json out.json all "{\"choose\":true}"      # ask the model only when the rule is not satisfied
python gate.py cases.json                                          # the rule alone, nothing is sent
python faults.py cases.json                                        # faults of letter style against the rule
python show.py out.json
```

The 15 committed equations are the harder part. On 2026-12-27 version 3 had 11 of 15 right with the characters of the PDF and 8 of 15 from the picture only (version 2: 10 and 10). The model does not answer the same way each time.

An equation may have a list `more`: other readings of the same picture, for example at other sizes. With `choose` on, the rule looks at each of them.
