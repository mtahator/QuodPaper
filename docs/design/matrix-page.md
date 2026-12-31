# Design: the comparison matrix as a page

Status: built 2026-12-31 for 0.3.2 (founder request: "a full page, not a pop-up; a larger place to ask, where one can type well; matrices shown clean and exact; a table that is readable and beautiful")
Builds on: `docs/project-map.md` #matrix (the engine did not change); design language §3–§7, §11.

## What it is

*Compare in a matrix* opens a page over the whole Library, below the top bar. Papers are rows, questions are columns.

1. **Head:** back (also Esc), *Compare 4 papers*, how many cells are there, and a thin line that grows with them. On the right: show or hide the questions, show or hide the quotes, *Export* (copy or save as Markdown or CSV), and *Fill the matrix* / *Go on* / *Stop*.
2. **The question:** a wide card with 18 px type that grows with the words, up to a third of the window. Enter asks all papers at once, Shift+Enter begins another question; each line becomes a column. While cells are being filled a new question joins the same run. Below it, the eight ready questions in two groups, to press on and off. The whole part folds away and gives its room to the table.
3. **The table:** questions stay at the top and papers at the side while it scrolls. In a cell the answer comes first, in reading size; below it the page to open and the words it rests on, three lines, all of them on a click. *Not stated* is grey, and *Not proven* has the colour of a warning, so neither looks like an answer. A cell being read shows two grey lines; one that failed offers *Try again*; *Make again* shows on hover.
4. **A column** has a menu: edit the question, move left or right, take out. Taking out a column does not delete its answers: they are there when the question comes back.

## What stays

- The questions stay for the next matrix (`ep.matrix-columns`), and so do the choices to show quotes and questions.
- Opening a page from a cell leaves the matrix open: it is there again in the Library. Opening the library question or the map closes it.
- While it is open the papers behind it have no keys: Delete removes nothing.

## Checks

| Part | Test |
|---|---|
| Lines to questions, moving columns, what is read back, a question that joins a run | `ui/reader/tests/matrix.test.mjs` |
| The page in the app | `e2e/controls.mjs` (copy, page chip), `e2e/find.mjs` (`matrix_cells_rest_on_quotes`), `e2e/layout.mjs` (`matrix_page` at every size, `esc_leaves_the_matrix_page`) |
