# Understanding engine — contract

Version: 0.14.0     Stability: experimental      Tier: T1
Crates: `ep-understanding-contract` (types), `ep-understanding-core` (pure: tables, symbols, units, numbers), `ep-understanding` (facade)

## Purpose
Explain and understand a paper (Draft 2.2 §14.5). Phase 1 builds the Reader commands of §28.6 first; the method graph follows in Stage 3. First slice (P1.M5.UND.1–2): `explain_span`. Second slice (P1.M5.UND.3–6, 8): objects on the page.

## Commands

| Command | Input → Output | Permission |
|---|---|---|
| `understanding.explain_span` | `ExplainRequest` → `Explanation` (streamed when `stream` is set) | read |
| `understanding.explain_region` | `ExplainRegion` → `ObjectExplanation` (paragraph, equation, figure or table: what is there decides) | read |
| `understanding.explain_equation` | `ExplainRegion` with `object` → `ObjectExplanation` | read |
| `understanding.explain_figure` | `ExplainRegion` with `object` → `ObjectExplanation` | read |
| `understanding.table_answer` | `TableQuestion` → `TableAnswer` | read |
| `understanding.look_at_figures` | `LookAtFigures` → `FiguresSeen` (kept with the paper) | create |
| `understanding.figures_seen` | `{ paper, file }` → `FiguresSeen` (what is kept; no model) | read |
| `understanding.math_markup` | `MathMarkup { formulas: [{ latex, display? }] }` → `MathDrawn { drawn: [{ mathml, unknown }] }` (no model; at most 500) | read |
| `understanding.math_words` | `MathWordsRequest { file? }` → `MathWords { commands, paper }` (formula hints; no model) | read |
| `understanding.continue_notes` | `ContinueNotes { file, before, after?, stream? }` → `Continuation { text, evidence, compare: [UnprovenEquation], model, total_ms }` (streamed when `stream` is set) | read |
| `understanding.review_links` | `ReviewLinks { file, pages?, background, again }` → `LinksReviewed { checked, kept, changed, added, unsure, model, total_ms }`: the language model checks the author–year, narrative and PDF-link citation markers the rules doubt (the entry does not fit the name and year at the marker, or was chosen among several) (right / wrong with a better entry / unsure; a change only when asked twice with the same answer) and, in papers that cite by name and year, finds citations the rules missed outside the reference list (kept only when the sentence has the entry's surname and year), and reads entries whose authors or year the rules could not (task `refs.parse`; a field is kept only when it is in the entry, as `document.set_reference_fixes`; counted in `repaired`). Results go to `document.set_link_overrides`; nothing in the detection changes. Up to 20 links go in one question, one paper is checked at a time, and cancelling asks nothing more and keeps what was found. What this model has looked at with these prompts is remembered with the project (`document.links_checked`) and not asked about again, unless `again` is set or its words changed. Tasks `links.check`, `links.confirm`, `links.find` | create |

`ExplainRequest { file: BlobRef, page, selection, before?, after?, depth?: simpler | normal | deeper, stream?: { id } }`
- `selection` is the selected text (a word, term, symbol or sentence); `before` / `after` are up to 500 characters of the text around it on the page. When they are missing, the engine reads them from the page.

`Explanation { selection, text, status: unchecked | checked | corrected, evidence: [Evidence { page, y, quote }], model, timings: { first_token_ms, draft_ms, check_ms, total_ms } }`

Error kinds: those of `inference.complete` (`no_model`, `no_runtime`, …), plus `empty_selection`.

### understanding.suggest_folders (founder request, 2026-11-24)
`SuggestFolders { papers: [{ id, title, file, about? }], folders: [{ id, name }], stream?: { id } }` → `FolderSuggestion { folders: [{ name, existing?, papers: [id] }], unsure: [id], model, total_ms }` (permission: read)
- **It only suggests.** Nothing is moved; the window applies what the person approved (`workspace.apply_folders`), with undo.
- The model is asked twice, both with an enforced schema: which folders (short names, about one for every three papers and at most 8; existing ones where they fit), then which of them for each paper, or "Other". The second schema allows only those names, once per paper: **every paper is in exactly one folder or in `unsure`**.
- It sees the title and the first 220 characters of the first page, in the data section. At most 300 papers, 25 per question.
- Progress: `understanding.sorting { id, step: reading | thinking | sorting, done, total }`. Cancelling stops the model. Error kinds: `nothing_to_sort`, `too_many`, and those of `inference.complete`.
- Model: the one chosen for the task `sort`.

### Writing notes (founder request, 2026-11-29; design `docs/design/notes-writing.md`)
- `math_markup` draws LaTeX as MathML Core in Rust (`core/src/mathml.rs`): the output is always well-formed and escaped; a command it does not know is shown as written and named in `unknown`.
- `math_words` gives every command it draws (`insert` has a `#` for each place to fill, `preview` is its MathML) and, with `file`, the paper's own symbols (`PaperSymbol { latex, printed, meaning, page, preview }`, at most 200, first definition), found by code in the first 60 pages and kept in memory while the app runs.
- `continue_notes` suggests the next sentence or two after the cursor. The notes (last 1,500 characters before, 300 after) and the passages of the paper they are about (pages of their location chips first, then a search; at most 5) with its equations and symbols are sent in the data section, never as instructions. Whole sentences only; it may hold `$…$`. Nothing is written: the window keeps it only on the person's Tab. `evidence[0]` is the passage a kept suggestion's chip points at. Streams as `understanding.explaining { id, phase: draft, text }`. Model task `notes.continue`. Error kinds: `nothing_to_continue`, and those of `inference.complete`.

### Objects on the page (P1.M5.UND.3–6, 8; 2026-11-25)

`ExplainRegion { file, page, object?: id, rect?, paper?, depth?, stream? }` — `object` is an id of `document.objects`; without one, the object that `rect` covers best; without that, the text inside `rect` is a paragraph.
`ObjectExplanation { kind: paragraph | equation | figure | table, page, object?, label?, text, status, evidence, symbols: [Symbol], units?: UnitsCheck, latex?, compare: [UnprovenEquation { label?, page, y }], seen?: FigureSeen, based_on: [caption | text | mentions | words | cells | formula | picture], left_out, model, timings }`

Every kind: **what is known by code first** (symbols, places), then a streamed draft, then the check of `explain_span` against the same text, then the **checks by code**: abbreviations of the object are given to the model with what the paper says they stand for; other words that spell one are replaced by the paper's, a sentence that says it stands for something else is left out; a sentence with a number that does not stand in what the model was given is left out (`left_out` counts both; then the status is `corrected`, or `unchecked` when the check did not answer). Evidence: the places used (caption, mentions, paragraphs), verbatim. Formulas a model writes as LaTeX in its sentences are shown as plain text (`λ_i`, `x_i^obs`), also while they stream (a formula appears when it is complete); this holds for every answer of the engine.
- A caption stands for its figure or table. Mentions are found with `document.search` ("Figure 3", "Fig. 3"); the object's own caption is not one of them.
- A figure or table the paper says nothing about gets an empty `text`, without asking the model.
- A sentence cut off at the end of the answer is left out (also in `explain_span`). A correction that talks about the draft instead of the thing, or that says less than half as many sentences, is not used (`unchecked`).

- **Paragraph:** its text, with what stands just before and after.
- **Table:** caption, cells, the places that mention it, and an outline made by code (how many rows, the smallest and largest of each column of numbers). The cells are those of `document.table`, as *Open as table* shows them; every one of them goes to a model that reads 16 000 tokens or more. When they cannot be read, the words printed inside the table are given and said to be so (`based_on` has `words`, not `cells`).
- **Figure:** caption, the places that mention it, the words inside it and, when the picture was looked at before, what was seen. No change of model. `based_on` says what was used; the window says in words when the picture itself was not looked at.
- **Equation:**
  - *Symbols:* every symbol of the LaTeX (`T_{in}`, `\dot{m}`, `\alpha`; not functions, operators or numbers). Its meaning is searched in the paper by code ("where T is …", "T: …", a list of symbols), nearest place first; what is left is asked of the model with an enforced schema, and kept **only when it stands in the text given, word for word**. `Symbol { symbol, shown, meaning?, unit?, page?, y?, quote? }`; one without a meaning is listed without one.
  - *Units:* `UnitsCheck { result: consistent | inconsistent | unknown, sides: [unit], missing: [symbol], unread }`. Code only: the LaTeX is read as a formula and the units of the symbols are carried through it. `consistent` only when every term is known; a formula that cannot be read is `unknown` with `unread: true`.
  - *Not proven* (ADR-019, `document.equation` says `check: compare`): the model is given the LaTeX as *not proven, may be misread*, with the text of the PDF beside it, and is told not to state its form as a fact. A number that stands only in that LaTeX stands nowhere (`left_out`). There is no `units`, a symbol without a meaning in the paper is not listed, and `compare` names the equation for the reader to look at. *Notes: Continue* marks such an equation the same way and names in `compare` those its text may rest on.
  - Without LaTeX (no formula model) the symbols are those defined nearby that occur in the printed equation, also in mathematical letters with spaced subscripts; the units are `unknown` with `unread: true`. A formula is never the meaning of a symbol.

`understanding.table_answer`: `TableQuestion { file, object: { page, id }, question, exact? }` → `TableAnswer { question, text, op, cells: [CellRef { row, col, text, rect, role: answer | used }], value?, unit?, status: computed | read | not_in_table, reason?, model, total_ms }`
- The model only fills a plan (enforced schema): `op` one of value, list, largest, smallest, average, sum, count, difference, ratio, change, none; `columns` and `rows` from **the table's own names**; `where` conditions on columns. The cells are chosen, the number computed and the sentence written **by code**. Where the question says a name of the table itself, the plan is narrowed to it. The sentence says what was done ("Smallest of RMSE (K) over 6 rows: 0.31 K, for PINN").
- Not computed (`reason`): the table does not hold it (`none`, nothing selected), cells that are not numbers or hold one that is not read ("<0.001"), different units added up, more than 120 rows or 24 columns.
- **A question never ends without words.** What cannot be computed, for any of these reasons or because the plan was unusable, the model reads from the whole table (task `table.read`; as many rows as it can take, those that share words with the question first; the words in the box when there are no cells): `status: read`, `op: read`. Every number must stand in the table and no statement may contradict its cells (corrected once, task `table.read.correct`, then taken out). When the table does not give it, `text` says what it gives instead (`not_in_table`), by code when the model has nothing usable.
- `exact: true` gives only what is computed: an empty `text` with a `reason`, or `too_large`. The chat's calculator asks this way.

`understanding.look_at_figures`: `LookAtFigures { paper, file, objects?: [{ page, id }], consent, stream? }` → `FiguresSeen { figures: [FigureSeen { object: { page, id }, label?, text, model, at_ms }], total, model?, total_ms }` (`total` = the figures of the paper)
- Without `consent: true` it fails with `consent_needed`. Without `objects`: every figure of the paper that was not looked at yet.
- Kept piece by piece with the paper (`workspace.save_figures`), so an early end loses nothing; what is kept for another version of the file or another place is not used.
- Progress: `understanding.looking { id, done, total, label, text }` (`text` = what is read so far of this picture).

`understanding.methods`: `MethodsRequest { file, ask_model? }` → `MethodsCard { lines: [MethodLine { field, value, quote, page, y, by_model }], asked, model?, total_ms }` (plan 2026-12-12 C8)
- `field`: `sample_size`, `design`, `data`, `software`, `reference_genome`, `hardware`, `statistical_model`, `correction` (multiple comparisons: FDR, FWE, Bonferroni …).
- **Code first:** patterns over the paper's text ("N = …", "312 patients", "randomized controlled trial", "R 4.2.1", "STAR 2.7.10a", "GRCh38", "NVIDIA A100", "linear mixed-effects model", "Benjamini–Hochberg" …), at most four lines of a field, each value once. Each line has the **sentence it stands in**, word for word, and where it is (`page`, `y`).
- **The model only for the rest** (`ask_model: true`; task `methods.card`, enforced schema): it is asked about the fields code left empty, from the paper's text, and must give a quote; a line is kept only when its quote stands in the paper word for word (spaces, line ends, hyphenation, ligatures and capitals aside: the rule of `ep-text`) and holds its value — else it is dropped. `by_model` marks those lines; `asked` says the model was asked.
- A field with nothing found is left out. At most 60 pages are read.

`understanding.glossary`: `GlossaryRequest { file }` → `Glossary { entries: [GlossaryEntry { term, meaning, kind, page, y, latex?, from }] }` (P1.M7.UND.2, plan C12)

`understanding.translate`: `TranslateRequest { text, paper?, file?, page? }` → `Translation { text, from, english, lost_numbers, model }` (read); `empty_selection`, `too_large` (over 4000 characters), `bad_output` (the model did not put it into English, asked twice). The language is told by code (`ep_text::language`), with that of the page when the selection is too short: English is given back at once, without a model. With `paper` the model is told its title. Persian and Arabic digits, their decimal and thousands signs and `٪` become Latin ones by code.
- `kind`: `abbreviation` (the words the paper gives for it where it defines it, "precessing vortex core (PVC)" or "PVC (precessing vortex core)"; the letters must fit the words), `term` ("X is defined as …", "we define X as …"), `symbol` (from `math_words`: "where X is …", nomenclature tables).
- Code only, no model: nothing is made up. Each entry is the first place it is defined; entries are sorted by term, case aside. At most 60 pages are read.

Error kinds besides those above: `no_object`, `not_a_table`, `too_large`, `empty_question`, `consent_needed`, `no_vision_model`.

## How it works (spike S3, ADR-005)
1. **Draft:** the model explains the selection in 2–3 sentences from the nearby text only, starting with the selection itself (prefill), at most 150 tokens. It streams as `understanding.explaining { id, phase: "draft", text }`.
   **An abbreviation** begins with what the paper itself says it stands for ("precessing vortex core (PVC)", "PVC (precessing vortex core)"; the letters must fit the words; the last definition at or before the page counts), found by code before the draft. A correction that does not say those words is not used (`unchecked`).
2. **Passages (deterministic, during the draft):** `document.search` finds where the selection appears in the paper (exact words, with the 40 words around each hit, which is where an abbreviation's long form stands); definitions first ("… (PINN)", "PINN = …"), then other pages; at most 6 passages of 400 characters are the evidence.
3. **Check:** the model is given the draft and the passages and answers "OK" or a corrected explanation. "OK" first, with no reservation after it → `checked` ("OK, but …" → `unchecked`); a corrected text of ≥ 8 words → `corrected`, which replaces the draft and is sent as `phase: "check"`; anything else, or no passages → `unchecked` (the draft is kept).
4. The passages are sent in the request's `data` section, never as instructions; the nearby text is data too. The selection (at most 300 characters) is quoted inside the question, because the question is about it.

## Events (hub)
- `understanding.explaining` `{ id, phase: draft | checking | check, text }` — the text so far of the answer shown: the draft while it streams (`draft`), the finished draft while it is checked (`checking`), the corrected text if there is one (`check`).

- `understanding.explained` `{ file, paper?, page, kind: selection | object, about, text, model, assets: ["task@version"], sources: [{ page, quote }] }` — an explanation was made (of a selection, a region, an equation or a figure); the Knowledge engine keeps it as provenance (PRV.1).
- `understanding.symbols` `{ id, symbols }` — the symbols of an equation, as they are found (sent again when more is known).
- `understanding.looking` `{ id, done, total, label, text }` — pictures looked at, and the text of the one being read as it grows.

## Uses (contracts only)
- `inference.complete`, `inference.vision_read`, `document.search`, `document.text`, `document.objects`, `document.contents`, `document.region`, `document.equation`, `document.table`, `document.info`, `workspace.save_figures`, `workspace.get_figures`.

## Guarantees
1. The paper's text is never sent as instructions (Inference guarantee 2).
2. The status is honest: `checked` only when the model said OK against at least one passage; `corrected` only when the corrected text replaced the draft.
3. Evidence quotes are verbatim: they are cut from the page's text at the hit (white space collapsed, whole words).
4. Explaining never changes the paper or its preparation.
5. A number in the explanation of an object stands in what the model was given.
6. A meaning or unit of a symbol stands in the paper, at the place named.
7. A table's answer is computed by code from the cells it names.
8. A picture is looked at only with consent, on this computer.

## Budget (design language §17, plan P1.M5.UND.2)
- First token < 500 ms (GPU, model loaded); checked answer < 2 s (S3 baseline with Qwen3-4B: 2.8 s — the draft is capped at 150 tokens and the passage search runs during the draft).

- Objects: what code knows (symbols with their meanings, what a figure is based on) < 300 ms; figure explanation from what is kept < 1.5 s to the first full sentence (model loaded); table answer < 2 s.

## Quality
- Prompts, prefills and limits are an asset (`engines/understanding/facade/assets/explain.toml`), with a version; the depth (`simpler`, `deeper`) is in it, not in code.
- Core tests: table operations on written tables, symbols and definitions, abbreviations, formulas as plain text, units algebra, numbers check. Facade tests with Replay (`objects.rs`).
- Golden set (`fixtures/golden/explain.toml`), run with the real model: `cargo test -p ep-understanding --release --test golden -- --ignored --nocapture`. Measured 2026-11-25 (Qwen3-4B Q4_K_M on 4 GB): passages 78/78 (2.9 s each), figures 14/14 (3.4 s), tables 8/8 (4.5 s), equations 9/9 (5.5 s), table questions 16/16 (3.6 s). The times are above the budget: the check is a second answer.
- Conformance with Replay recordings (`engines/understanding/facade/tests/explain.rs`): draft → checked, draft → corrected, no passages → unchecked, evidence verbatim, data section.
- Golden Explain set (P0.C.2) with the real model when present: ≥ the S3 result (98% correct after the check with Qwen3-4B).

## Changelog
- 0.14.0 (2026-12-27): an equation whose reading is not proven is told as such, gets no units check, and is named in `ObjectExplanation.compare` and `Continuation.compare`.
- 0.13.0 (2026-12-26): a table answers in words when nothing can be computed (`TableStatus.read`, `TableQuestion.exact`); numbers with an interval, a share or an error in brackets, "2.4M" and "$12" are read; a cell like "<0.001" is never left out of a largest or a sum without a word.
- 0.12.0 (2026-12-25): an explanation with nothing after the words it begins with is `empty_answer`, never a text; a table whose cells cannot be read is explained from the words printed in it (`based_on: words`); a model that reads much at once gets every cell; `translate` writes Latin digits by code and gives the model the paper's title. `review_links` asks about many links at once, remembers what it has checked and has `again`.
- 0.11.0 (2026-12-23): explanations and the glossary know what an abbreviation stands for in the paper when it does not define it, and what a person said (`knowledge.meanings`); `GlossaryEntry.from` (`paper`, `cues`, `person`).
- 0.10.1 (2026-12-23): the glossary lists each meaning of an abbreviation, when a paper gives two; "H2", "CO2" and "DeepONet" are found; "CfD" and "CFD" are one spelling in `explain_span` (`ep_text::abbreviations`, shared by all engines).
- 0.10.0 (2026-12-22): `translate` finds the language by code, not by the model, for about 70 languages; `file` and `page` help with a short selection; English needs no model (`model` is empty then); a translation that is not English is asked for once more, then `bad_output`.
- 0.9.1 (2026-12-22): what is said of a table is checked against its cells by code (corrected once, task `explain.table.correct`, then taken out and counted in `left_out`); `understanding.explained` names its prompts (`assets`); "OK, but …" is not `checked`; numbers, sentences and quotes are compared by the rules of `ep-text`; `review_links` keeps each batch as it is confirmed; `math_words` reads the pages `document.info` counts and keeps only a whole list.
- 0.9.0 (2026-12-13): `translate` — a selection into English with the model; numbers lost in the translation are named (P1.M7.UI.2, plan C12).
- 0.8.0 (2026-12-13): `glossary` — abbreviations, defined terms and symbols, each where the paper defines it (P1.M7.UND.2, plan 2026-12-12 C12).
- 0.7.0 (2026-12-13): `methods` — the methods and statistics card, code first, every line with its located quote (plan 2026-12-12 C8).
- 0.6.0 (2026-12-13): `review_links` (with `repaired` entries) — the language model reviews citation links; corrections are Document link overrides (plan 2026-12-12 A6).
- 0.5.1 (2026-12-08): the event `understanding.explained` after every explanation, for provenance (M6 PRV.1).
- 0.5.0 (2026-11-29): writing notes — `math_markup` (formulas drawn as MathML, no model), `math_words` (formula hints with the paper's own symbols), `continue_notes` (a suggestion on request, evidence with it); prompts version 4.
- 0.4.0 (2026-11-25): objects (`explain_region`, `explain_equation`, `explain_figure`, `table_answer`, `look_at_figures`, `figures_seen`), depth, prompts as an asset; `explain_span` begins an abbreviation with the paper's own words; golden set.
- 0.3.1 (2026-11-24): any number of papers fits one question; a part that cannot be read stays where it is instead of failing the whole.
- 0.3.0 (2026-11-24): `about` of a paper (its summary) is used instead of its first page.
- 0.2.0 (2026-11-24): `suggest_folders`.
- 0.1.0 (2026-11-21): `explain_span` (P1.M5.UND.1–2).
