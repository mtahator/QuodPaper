# How accurate are the answers?

tags: accuracy, evaluation, benchmark, numbers, tables, memory, 8 gb, small model

What was measured, with which model, and what still goes wrong. Measured on 2026-12-22 and 23 on the code after
0.1.0-alpha (the part on a server: on 0.2.1), on one laptop (Ryzen 7 5800H, 16 GB RAM, 4 GB graphics card), one run of each. The papers
are open-access; the questions and their expected answers are in the repository.

## Questions on numbers and tables

28 questions on papers with tables: 24 the paper answers, 4 it does not. The last two, on amounts of
CO₂, were added for the last row; the rows above it are of 22.

| Model and version | Right | Wrong | Refused though the paper answers | Rightly refused, of 4 | Each |
|---|---|---|---|---|---|
| Qwen3-4B, before the changes below | 13 of 22 | 8 | 1 | 4 | 22 s |
| Qwen3-4B, with them | 19 of 22 | 3 | 0 | 3 | 30 s |
| Qwen3-4B, and with the rows asked for of long tables | 21 of 22 | 1 | 0 | 4 | 29 s |
| Qwen3-4B, and with formulas known in every spelling | **24 of 24** | 0 | 0 | 4 | 25 s |
| LFM2.5-1.2B, with them | **0 of 22** | 15 | 7 | 0 | 6 s |

What changed after 0.1.0-alpha: the app looks up tables cell by cell before the model writes, works out differences
itself, and checks every number of the answer against its own row and column. This needs the page models
(Settings, or the first-run setup); without them a table is only text. Since then a table too long for the
model is no longer left out: it gets the rows and columns the question asks for. Common formulas are one
word however the paper sets them ("CO2", "CO₂", "CO 2"), and the 2 in them is no number.

## Other questions

64 questions on what papers say, with Qwen3-4B: the page that holds the answer is cited in 52 of 55, the
expected words are in 53 of 55, and 8 of the 9 the papers cannot answer are refused. The ninth asks how
many patients took part in a clinical trial, of a paper that has none.

## With a model on a server

Measured on 2026-12-25 on 0.2.1, with `gpt-5.6-luna` on an OpenAI-compatible server: 24 questions on open-access
papers, of which the papers answer 19 and not the other 5. Each question was asked three times, six at once.

| Way of answering | Right, of 57 | Said that it is not in the paper, of 15 | Middle time of a round | Longest |
|---|---|---|---|---|
| *Facts* | 56 | 13 | 7–22 s | 49 s |
| *Understanding* | 56 | 11 | 8–9 s | 24 s |

- The two that are not right gave one half of a question with two halves, and said that the other half was not found.
- Of the six that did not say "not in the paper", five answer the question which quantum computer was used with
  "none: the networks were trained on a laptop", with the page: true, but marked as *supported* like an answer. The
  sixth says that the paper describes no such algorithm, also marked as *supported*. None made up a fact.
- The time is mostly the server's: the same question took 7 s in one round and 22 s in another.

## What still goes wrong

- **A citation is not a proof.** It says where the answer comes from, not that the model read it rightly.
  Open the page for anything you will use.
- "Supported" means that the numbers and pages passed the checks. A weak model can write sentences that
  pass and answer nothing: LFM2.5-1.2B did so often.
- Asked for one entry of a table with several panels, the chat gave the right one and, beside it, a number
  from another part of the paper.
- Some right answers are marked "partly supported" (5 of the 24): the check is stricter than it should be.
- An answer can change from one run to the next. Asked for a model that is not in the table, the chat
  refused in this run, but in another gave the error of a different model and said so.

## Memory and small computers

The app, its window and its model servers together, two papers open, the graphics card off:

| Model | Most memory in use | An answer took |
|---|---|---|
| Qwen3-4B (2.5 GB file) | 4.8 GB | 35 to 46 s |
| LFM2.5-1.2B (0.7 GB file) | 2.4 GB | 12 to 28 s |

- **16 GB** is what we recommend for a local model.
- **8 GB was not tested on such a computer.** By these numbers Qwen3-4B leaves little room beside the
  system. The 1.2B model fits, but do not use it to ask papers: see above. A model server you connect to
  needs none of this memory.

## How to read this

- The set is small, and the app was improved with these questions in view. New questions would be a
  fairer test, and other papers will give other results.
- Of larger models only the one on a server above was measured, and only with the 24 questions.

## Repeat it

`EP_LLM_DIR` is a folder with the GGUF model and the search model (`e5-small-v2-q8_0.gguf`), `EP_MODELS_DIR` the
folder of the page models. Without the search model passages are found by words only, and the results are not
comparable with those above:

```
cargo test --release -p ep-orchestration --test numbers -- --ignored --nocapture answers_with_the_real_model
cargo test --release -p ep-orchestration --test numbers -- --ignored --nocapture ordinary_questions
node e2e/memory.mjs <reader.exe> <scratch-dir> <out-dir>
```

The design behind it: [table numbers](design/table-numbers-2026-12-22.md),
[rows of long tables](design/table-rows-2026-12-22.md), [tools over papers](design/harness-2026-12-22.md).
