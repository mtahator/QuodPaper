# Future features

Ideas the founder wants, not yet planned or built. One section for each idea. When work on one begins, it gets a design note in `docs/design/`, then a contract, then code, and its section here becomes a link.

| Idea | Asked for | State |
|---|---|---|
| [Reading cards](#reading-cards) | 2026-12-24 | Idea; cutting tried once, outside the app |

---

## Reading cards

**Read a paper card by card instead of scrolling the PDF.** Each card is one small, readable piece of the paper, with its formulas and figures. The reader always sees what is read and what is left.

This is for reading, not for giving talks.

### The card
- **Cut out of the real page**, drawn sharp at the size of the window. The text is not set anew, so no formula, sign or number can change.
- One or a few whole paragraphs, or one figure, table or formula with what belongs to it. A card fits the window; a piece that is taller scrolls, and the card says so.
- It shows its section and page. A small page beside it shows where it stands, and one key opens that place in the normal view.

### Reading
| Do | How |
|---|---|
| Next, back | → and ← |
| Read, and go on | Enter |
| Read again later | One key: tomorrow, in a week, or a chosen day |
| Highlight, note, explain, ask | As on the page. Card and page are the same place, so a mark is seen in both |
| See the whole paper | A strip of all cards by colour: read, read again, not yet |

- A paper opens at the first card not yet read.
- *Read* is set only by the person, never by time or scrolling.
- The status belongs to the text of the card, not to its number. If the file changes and a status cannot be placed surely, it is shown to the person, not guessed.

### Rules for cutting
1. A paragraph stays whole, also when it runs over a column or a page.
2. A formula stays with the sentence that leads to it.
3. **A figure or table is one piece with its legend, panels and caption.**
4. A heading never stands alone.
5. Running heads and page numbers are left out. The reference list is not made into cards; citations open in place.
6. **Every part of the page is in a card or in a list "left out" that can be opened.** Nothing disappears in silence.
7. If the parts of a page are not known well enough, the whole page is the card.

No language model is needed.

### What is there already
`document.contents` (sections), `document.objects` (text, headings, figures with their panels, tables, equations, captions, with their places), `document.furniture` (running heads, page numbers), `document.region` (a sharp picture of a part of a page) and the annotations, which are tied to places on the page.

**To find out first:** without the optional layout model, objects come from text rules only. Are they then good enough for cards?

### First try, 2026-12-24
A small separate program cut four PDF files by gaps and headings only; it did not use the commands above.

| File | Pages | Cards | Rows of the page lost |
|---|---:|---:|---:|
| Statistical paper with formulas, tables and figures | 36 | 87 | 0 of 1,333 |
| Statistical paper | 21 | 47 | 0 of 724 |
| Article with much program code | 29 | 67 | 0 of 1,038 |
| Persian article | 6 | 13 | 0 of 187 |

What went wrong:
- **The legend of Figure 2 landed under Figure 1**, so the curves could be read wrongly. This is the reason for rule 3.
- An address and some table rows were taken for headings.
- No heading was found in the Persian file.

Not tried: two columns, scanned pages.

### Good enough when
- in every paper of `fixtures/`, each visible part is in exactly one card or in *left out*;
- 100 figures, compared by hand, each have their own legend and caption;
- two-column papers and right-to-left papers come in the right order;
- a highlight made on a card stands at the same place on the page, and the other way round.
