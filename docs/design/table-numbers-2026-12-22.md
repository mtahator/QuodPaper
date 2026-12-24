# Answers about tables: every number in its own row and column

Asked of a results table, the chat gave a number to the wrong method (0.226 °C, PhysNet's error, for
the plain MLP), said a value "is not provided" that stands in the table, and said "below 0.5 °C for
all models" where one is 1.413 °C. All three carried the right page. The number check (contract,
*Chatting* 3) asks whether a number stands in the cited passage near a name of the answer; in a
table every number stands near every name.

## 1. What changes

1. **The model reads the cells.** A passage that lies on a table, or a question that names one
   ("Table 2"), brings the table as the Document engine reads it (`document.table`), written row by
   row with the column's name at each value. Of tables over 1 500 characters the rows and columns
   asked for are shown (docs/design/table-rows-2026-12-22.md); the check uses the whole table. At most 4 tables per answer.
2. **Code compares the answer with the cells** (`ep_text::tables`, `foundation/text/src/tables.rs`):
   - *A number and its name.* The number belongs to the name it is written with: `MLP: 0.209`,
     `MLP (0.209 …)`, `0.209 for MLP`. It is refuted when it stands in the table, but not in the row
     or column of that name, or not where the row and the column of the statement meet. The lines
     above a list item count as part of it ("For the hidden state:").
   - *"Not given".* Refuted when the statement names one row and one column and that cell holds a
     number.
   - *"Below 0.5 for all models".* Refuted when one of the cells it speaks about is not.
3. **One correction.** Refuted statements go back to the model once, with what the cells say (task
   `chat.correct`). What is still refuted is taken out, as a number without a source is.

## 2. What it does not do

- A statement is refuted only when the cells contradict it. When it cannot be tied to a row or a
  column ("our network"), it is left to the number check.
- Whole numbers under 100 without a percent sign are not compared: they are mostly counts.
- Comparisons without a number ("lower than") are not checked.
- Tables come from the layout model. Without it (it is optional) or on a scanned page whose table is
  not found, answers are checked as before.

## 3. Results

- The two answers of the first README, given again word for word by a recorded model on the paper
  itself (arXiv 2111.12066, Table 2): all three faults are found, and only those lines go
  (`engines/knowledge/facade/tests/tables.rs`).
- Qwen3 4B Instruct (Q4_K_M) on the same two questions: every number in its own cell, plain MLP
  0.209 and 1.413 °C. Both are in the golden set.
- Found on the way: rows of words under one heading ("Optimizer | Adam") were read as headings.
- All golden questions of that paper with the same model: page cited 1.00, expected words 1.00,
  refusals 1.00, so the check costs no right answer there.
