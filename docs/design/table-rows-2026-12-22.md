# Long tables: only the rows and columns a question asks for

Two of the three number questions the chat still got wrong (docs/accuracy.md) had one cause: the
table was read rightly, cell by cell, but was longer than 1 500 characters and so was not shown to
the model. It answered from the caption. The chat also said little of what it was doing while it
looked.

## 1. A part of the table

A table that fits is shown whole, as before. Of a longer one the model gets the rows and columns
the question asks for:

1. **Code first** (`ep_text::tables`, no model). Every row has a full name: the headings it
   stands under ("Panel A: …, Nb"), its first cell, and, while two rows have the same name, the
   cells after it ("Direct, Full, GPT-4o, Text, T 1.5"). A row is asked for when the question names
   it whole, or names more of it than of any other row. Columns likewise, when the rows alone are
   still too long.
2. **Then the model** (task `chat.table_part`), when no name is met or the part is still too long:
   it gets the caption and the names, no values, and picks from a closed list. The rows the code
   found are kept too.
3. **Else** as many rows as fit, and how many are left out is said.

"Highest", "lowest" and the like are worked out by code over the rows and columns taken, or over the
whole table when no row is named, and given with the part: a small model does not find the largest
of many numbers well.

The model is asked for at most two tables of an answer. When the question names tables, other long
ones are not shown. The check of the answer still uses the whole table; a column that only says what
was set for a row ("T = 1.5") is not taken for a result.

## 2. What it is doing

While an answer is made the chat lists each step in plain words, the current one last:

- "Looking for tables that fit the question", "Comparing the headings of 8 tables with the question"
- "Working out the value from Table 1"
- "Reading 7 passages to see if they are enough"
- "Reading Table 1 (page 14, 26 rows)"
- "Finding the rows and columns of Table 1 the question asks about", "Using 8 of 26 rows of Table 1"
- "Writing the answer from 7 passages, with Table 1"
- "Checking every number against the passages and Table 1"

They come from `Chatting.detail` and, while the tools look, from the event `orchestration.looking`.
Only what is really done is said.

## 3. Measured

See docs/accuracy.md.
