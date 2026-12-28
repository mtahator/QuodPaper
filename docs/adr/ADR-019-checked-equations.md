# ADR-019: A formula reading is checked against the page, with a drawing by KaTeX

Status: **accepted for the work branch** (the founder approved the feature and its order on 2026-12-27; how the formula is drawn is decided here)
Date: 2026-12-27
Extends: ADR-015 (formula recognition)

## Context
LaTeX-OCR often reads an equation wrong and says nothing about it. A rule without a language model finds nearly all such mistakes (`spikes/s8-equation-loop/RESULTS.md`). It compares three things with the page:
- the signs, their levels, accents and letter style, with the characters and font names of the PDF;
- the place of each part in the picture;
- the shape of each part in the picture.

The last two need **the LaTeX drawn as a picture**, in letters like those of the page. The spike drew with KaTeX in Edge through Playwright, which an app cannot ship.

## Decision
1. **The app's own window draws.** The engine publishes `document.draw_formula`; the window answers with the command `document.formula_drawn` (MathML and, when asked, a grey picture).
2. **It draws with KaTeX 0.16.47** (MIT), kept in `ui/reader/public/katex/` (592 KB with fonts), loaded from the app itself when the first formula is checked. Nothing is downloaded and nothing is sent anywhere.
3. **KaTeX is used for the check only.** What the app shows, in notes, in the card of an equation and elsewhere, is still its own MathML. The founder's choice of 2026-11-29 ("no JavaScript math library", `docs/design/notes-writing.md`) was about shown formulas; for the check it is set aside, for the reason in the table.
4. **The rule is Rust** (`engines/document/core/src/intel/equation/`), a port of the spike: 1,840 verdicts were compared and none differed.
   Version 0.3.1 changed it: two signs that would fit better in each other's place are noticed (2/3 for 3/2), a bracket
   without its partner is a fault, short formulas can be proven, and the parts of `=`, *j* and small fractions are cut
   better. Measured in `spikes/s9-equation-boxes/RESULTS.md`.
5. **"Sure" needs everything.** The user sees *Sure* or *Not proven*. In doubt it is always the second:
   - a scan, hidden text or an unknown font;
   - no window (command line, MCP), or a window that does not answer in time;
   - a reading that was cut off;
   - an equation whose box may hold only a part of it, or whose picture has ink of something else at its edge.
6. **Readings and verdicts are kept apart.** LaTeX cached by older versions is never shown as checked. A verdict is kept only when the window answered every question.
7. **A picture model may correct the rest** (step 3), under these limits (ADR-020 changes two of them: a newly connected
   service does this work too, and connections may start it by themselves after one yes):
   - only an equation that is not *Sure*, only when the person asks for it, never in the background;
   - only with a model the person chose for this kind of work. There is no default, because this is the one place where the app sends a picture to a server;
   - the first time in each paper the app says what is sent and where. A paper that is kept offline is refused;
   - the model makes small edits; a second, blind reading by the same model has to agree when signs of the PDF are in doubt; the loop ends by its own rules (`correct.rs`, a port of `harness.py`);
   - its word is not a proof. The same rule judges the result, so most corrected equations still say *Not proven*, with the name of the model;
   - the result is kept, so an equation costs tokens once. A failure changes nothing.
8. **A person may correct the LaTeX by hand.** That a person wrote it is no proof: the same rule judges it. Connections use it also when it is not *Sure*, and say so (founder, 2026-12-28; ADR-020, point 8): the person compared it with the page. The rule judges a tidied form, so the proof counts only when what was written is drawn the same. It is kept in the project beside the readings and found again by its place on the page. No later reading and no model changes it, and the person can go back to the app's reading at any time.
9. **A person may confirm an equation** (founder, 2026-12-28). A tick in the card says that the page and the reading are the same. It is the person's word and never a proof: `check` stays as it was, the counts stay apart, and the two ticks differ in colour and in what they say (green *Confirmed by you*, blue *Sure*). The green one is shown when both hold. The tick belongs to exactly the LaTeX that was on screen: it goes when that LaTeX is edited, changed for the other reading, or read differently, and does not come back by itself. No model changes a confirmed equation. Connections use it as one that was edited. Only the window can set it: there is no tool of an assistant for it.
10. **The app says why** an equation is not proven, in one plain phrase kept with the verdict (`Equation.why`). A verdict from before this has none.
11. **Fonts that hold several alphabets are judged by character.** `txmia` and `txsym` of the newtx and txfonts families hold upright Greek, Fraktur and blackboard letters in one font. The font's own table says which letter is which; what it does not settle stays unknown, and so not proven.
12. **The order of the letters counts** (2026-12-28). Two letters of much the same shape in each other's place (*b* and *h*) can pass the picture. The PDF writes the letters in an order; the LaTeX must give the same one, with what is above a sign before or after what is below it. If not, the equation is not proven.

## Alternatives considered
Measured on 110 right LaTeX texts of equations that were not used for tuning:

| Drawing | The rule can prove | Note |
|---|---|---|
| **KaTeX** | **44 of 110** | the letters are those of most papers (Computer Modern) |
| The app's own MathML | 19 of 110 | the browser's math font differs too much in shape and place |

Not measured:

| Drawing | Why not |
|---|---|
| A TeX installation | hundreds of megabytes; the founder does not want it |
| A drawing engine of our own in Rust | much work, and it would have to be as good as KaTeX to be worth it |
| No picture, only the signs of the PDF | the PDF does not hold fraction lines, roots and many large brackets, so faults in them would pass |

## Consequences
- The installer grows by about 0.6 MB.
- On systems whose web view does not allow a picture to be made this way, no equation is ever *Sure*; nothing else changes.
- Papers set in other letters (Times, for example) are proven less often.
- *Sure* is a strong sign, not a proof in the mathematical sense; the picture of the page always stays beside the LaTeX.
