# Document engine — contract

Version: 0.19.0     Stability: experimental      Tier: T1
Crates: `ep-document-contract` (types), `ep-document-core` (pure logic), `ep-document-adapter-pdfium`, `ep-document-adapter-lopdf`, `ep-document-adapter-onnx`, `ep-document` (facade)

## Purpose
Read documents into structured, positioned content — and find things in them — for every host (Reader, Lab, CLI, Python, MCP).

## Commands

### document.search   (experimental, T1) — implemented in the core
Fast, deterministic, notation-aware word search with context. Full design: [`docs/design/document-search.md`](../../docs/design/document-search.md).

- **Input:** `SearchRequest { papers, terms: [Term { text, label? }], match: MatchOptions, context: ContextOptions, scope: Scope, limits: Limits, sort }`
  - `MatchOptions { mode: exact | word_forms (default) | fuzzy, similarity: 0.8, min_fuzzy_length: 4, notation: true, case_sensitive: false, whole_word: true, prefix: false, phrase_slop: 0, fold_accents: true }`
  - `ContextOptions { unit: words (default) | sentence | none, before: 12, after: 12, merge_within: 0, cross_pages: false }`
  - `Scope { pages: [PageRange], include_sections, exclude_sections }` — a hit's section is the nearest heading at or before it (`Hit.section`: number and title); the reference list is always a section of its own, whatever its heading says
  - `Limits { max_hits: 200, max_hits_per_term: 50, max_context_chars: 20000 }`
  - `sort: position (default) | score`
- **Output:** `SearchResult { hits: [Hit], counts: [TermCount], truncated, elapsed_us }`
  - `Hit { term, label, paper, page, matched, before, after, kind: exact | notation | word_form | prefix | substring | fuzzy, similarity, rects: [PageRect], section, char_range, merged }`
  - `TermCount { term, total, per_page, per_kind }`
- **Streaming** (added 2026-11-15, review R1): the command streams partial `SearchResult`s as pages are searched (pages near `near_page` first), each with `pages_searched` / `pages_total`; the final result is complete. A paper does not need to be prepared: page text is extracted on the way (once per file, shared with preparation) in the interactive lane. With a section filter, a paper's partial results come only once its last page is read (the headings are not known before).
- **Errors:** `EmptyQuery`; `TermTooLong(term)`; `InvalidOption(text)`.
- **Permission:** read.
- **Example:** `terms: ["C_p"]` on a paper containing `Cp`, `C_p`, `C_{p}`, `𝐶ₚ` and `C p` → five hits, kinds `exact`/`notation`, each with page, boxes and 12 words either side; "C. P. Burgess" is not a hit.

### document.metadata   (experimental, T1)
- **Input:** `{ file: BlobRef }` (the file is read through the host's `BlobAccess` port).
- **Output:** `PdfMetadata { title?, authors, doi?, arxiv?, pages, subject?, encrypted }` from the Info dictionary, cleaned: junk titles ("Microsoft Word - …", file names, template defaults) become `null`, authors are split, DOIs are found in custom keys, subject, keywords or title.
- **Errors:** `not_found`, `unreadable`.
- **Permission:** read.
- **Note:** many arXiv PDFs carry no Info metadata; with PDFium, page one fills the gaps (0.8.0): the arXiv stamp gives `arxiv` (no version) and, when no DOI is printed, the DOI `10.48550/arxiv.<id>`; the title is the largest lines near the top of page one. Snapshot over the fixture papers: `engines/document/facade/tests/metadata-snapshot.json`.

### Reading commands (experimental, T1) — P1.M2.DOC.1–6
All positions are in page space (points, top-left origin, rotation applied; ADR-003). Pages are 1-based. Errors: `not_found`, `unreadable`, `password_required`, `bad_page`, `timeout`. Permission: read.

| Command | Input → Output |
|---|---|
| `document.info` | `{ file }` → `DocInfo { pages, sizes: [PageSize], encrypted }` (every page size before anything is drawn) |
| `document.text` | `{ file, page }` → `PageText { page, text, boxes, words, lines, unknown }` (layout level 0; `\n` line ends, U+00AD soft hyphens; a line with right-to-left letters in reading order) |
| `document.paper_text` | `{ file, text_only?, background? }` → `PaperText { text_version, pages: [PaperPage], headings: [PaperHeading] }`: the whole paper at once (see *The whole text* below); cancellable |
| `document.render` | `{ file, page, width_px, colors?, background?, annotations? }` (`annotations: true` draws the annotations stored in the file, for printing an annotated copy) → `Rendered { page, image: BlobRef (PNG), width_px, height_px }` (render cache: one entry per file, page, colours and annotations, holding a few sizes. A picture is drawn at fixed widths, each about 1.41 times the one before, and a kept picture serves every request up to half its width, so the result's `width_px` is at least the width asked and at most twice it; a new, wider picture drops the kept ones between half its width and its width. At start, once a day, pictures no entry names and older than an hour are removed). `colors: { background, foreground }` (`#rrggbb`) draws the page for a dark paper: greys (paper, text, lines) are mapped from white → background to black → foreground; coloured figures keep their colours. Without `foreground` the page is only tinted: white → background, black stays, every other colour as ink on that paper |
| `document.thumbnails` | `{ file, pages?, width_px ≤ 512 }` → `[Rendered]`, streaming one item per page |
| `document.outline` | `{ file }` → `[OutlineItem { title, target?, children }]` (the PDF's bookmarks; generated outlines come in M4) |
| `document.links` | `{ file, page }` → `[Link { rect, target }]`; `target` is `page { page, top? }`, `url { url }` (http, https, mailto only) or `unsupported` (launch, script, other files: never followed) |

The PDF backend is the `PdfBackend` port; the `PDFium` adapter owns one thread, answers through a channel with a 30 s timeout, and keeps four documents open (ADR-003). Its queue has two lanes (review R2): requests for what the user sees go first; preparation, previews ahead (`document.render` with `background: true`), the search index and whole-paper geometry wait in the background lane and run in small pieces. Hosts find `PDFium` with `ep_document::find_pdfium()` (`EP_PDFIUM_DIR`, next to the executable, or `.natives/pdfium/bin`).

### The whole text (`document.paper_text`, experimental, T1)
For every user of "the text of the paper", so that none rebuilds it page by page.
- `PaperPage` = the fields of `PageText` (exactly what `document.text` gives: nothing blanked or joined), plus `source: pdf | ocr | unread` (`unread`: a scanned page not yet recognised, or a damaged one; this command does not run OCR) and `furniture: [TextRange { start, end }]`.
- `PaperHeading { number, title, depth, page, start, end }`: the heading line in that page's text; a section runs to the next heading. The reference list is always a section.
- **All positions are characters** (Unicode scalar values, not bytes) in that page's `text`, as in `TextSpan`; `boxes` has one entry per character.
- `text_only: true`: `boxes` and `words` are empty.
- `text_version` changes when the text does (a page was recognised, or the rules changed). The result is kept in the result cache per file and version; each page of the PDF is read once.

### Annotations (experimental, T1) — P1.M3, ADR-006
The store is the truth; a PDF is an export. Annotations belong to a **paper** (`PaperId`), so they survive "Save into PDF". They are kept in the engine's own database, `document.sqlite`, in the open library folder (ADR-010 amendment 1), reached through the host's `BlobAccess::project()` port. Positions are in page space.

| Command | Input → Output | Permission |
|---|---|---|
| `document.annotations` | `{ paper, file }` → `AnnotationSet` (the first time a file is seen for the paper, the annotations already in it are imported; ids the paper has used before are never imported again) | create |
| `document.annotations_of_papers` | `{ papers: [{ paper, file }] }` → `[AnnotationSet]`: what `document.annotations` gives, for many papers at once, in their order; a paper whose annotations cannot be read is left out. Cancellable | create |
| `document.annotations_apply` | `{ paper, ops: [add { annotation } \| change { annotation } \| remove { id }] }` → `AnnotationSet` (one undoable edit; removing a note removes its replies) | create |
| `document.annotations_undo` / `_redo` | `{ paper }` → `AnnotationSet` (undo: to the parent step; redo: to the child last left, else the newest) | create |
| `document.annotations_history` | `{ paper }` → `AnnotationHistory { paper, head, redo?, steps: [HistoryStep { step, parent, at_ms, changes, action: added \| removed \| changed \| several, kind?, page?, id?, text }], marks: [{ step, name, at_ms }] }` (oldest first) | read |
| `document.annotations_goto` | `{ paper, step }` → `AnnotationSet` (step 0: as first opened; undo up to the common ancestor, redo down; one write) | create |
| `document.annotations_mark` | `{ paper, step, name? }` → `AnnotationHistory` (no name or empty: the mark is taken off; at most 80 characters) | create |
| `document.annotate` | `{ paper, file }` → `Annotated { file, written, kept }`: a new file in the library's blob store = the given file's bytes + an incremental update with every annotation | create |
| `document.print_copy` | `{ paper, file, pages: [n], annotations }` → `BlobRef`: the chosen pages (none: all) as a PDF in the render cache, with the paper's annotations as they are now or with no marks at all (links and form fields stay). The paper's own file when nothing has to change. The paper, its annotations and `unsaved` stay as they are | read |

`Annotation { id, page, kind, rect, quads, paths, line?, color "#rrggbb", opacity, width, font_size?, category?, body, text?, author?, parent?, resolved, created_ms, modified_ms, pristine }`; kinds `highlight | underline | strike_out | squiggly | note | free_text | ink | rectangle | ellipse | line | arrow`; categories `definition | method | result | question | to_check`.
`AnnotationSet { paper, annotations, can_undo, can_redo, unsaved, revision }` (`unsaved`: changes not yet written into the PDF). Every change adds one to the paper's `revision` (counted since the engine started), and `document.annotations_changed { paper, changes, revision }` names it: who has a set of that revision or a later one has nothing to read.

**History is a tree** (design `docs/design/history-2026-12-14.md`): every edit is a step whose parent is the step the paper was at; an edit made after going back starts a branch and nothing is discarded. Steps are kept with their inverse and are not trimmed. Databases from 0.6.0 and before become one line (the head: the last step not undone).

Writing (ADR-006): standard subtypes with appearance streams; our id in `/NM`, category in `/Subj`, author in `/T`; notes get a closed `/Popup`; replies are `/Text` with `/IRT`; a resolved thread adds a `Review`/`Completed` state annotation. Unchanged imported annotations keep their original object; changed or deleted ones are dropped from `/Annots` (their popups and review states with them); kinds the Reader does not edit are never touched. Free text that is not Latin-1 has no appearance yet (P1.M3.PDF.5).

Errors: `no_project_open`, `invalid_annotation`, `conflict`, `write_failed`, `not_found`, `unreadable` (encrypted PDFs cannot be annotated yet).
Event: `document.annotations_changed { paper, changes: [{ action: added | changed | removed, kind, page, text, body }] }` after every change (`changes` lists at most 20 of a person's edit, empty for undo and redo; kept as provenance by the Knowledge engine).

Rendering: `document.render` and `document.thumbnails` leave annotations out of page images (the viewer draws them from the store).

### Document intelligence (experimental, T1) — P1.M4, ADR-007, ADR-013
Corrections of links and of reference fields are a person's work: they are kept by file in `document.sqlite` (table `correction`), not in the result cache, and each change is one transaction. Outside a library or project they cannot be written (`no_project_open`, as with annotations). Values an older version left in the result cache are taken over once.

A paper is **prepared** in the background: text → OCR (scanned pages) → outline → objects → links; `document.prepared` is published then, and again after the last stage, equations as LaTeX (formula model, about 1–3 s per equation). Every result is cached by file hash and implementation version, so preparing again costs nothing. Only complete results are kept (a formula with a line the model could not read is asked for again), and what was found in a scanned page is found again once it is recognised. Deterministic rules (the PDF's text, printed labels) come first; models fill what text cannot give. Pages are 1-based; positions in page space.

| Command | Input → Output | Permission |
|---|---|---|
| `document.prepare` | `PrepareRequest { file, first_pages }` → `Preparation { file, stages, image_only_pages }`, streaming; `first_pages` (the page in view) go first | read |
| `document.preparation` | `{ file }` → `Preparation` (state now, without starting work) | read |
| `document.objects` | `{ file, page }` → `PageObjects` with `DocObject { id, kind, rect, label, number, text, caption_rect, score, order, parts, panels }`; kinds figure, table, equation, heading, paragraph, caption, list, statement (Theorem, Lemma, Box …), …; a figure made of several pictures keeps them in `parts` and its lettered panels in `panels` | read |
| `document.region` | `RegionRequest { file, page, point or rect, width_px, colors?, exact }` → `RegionHit { object?, rect, image (PNG blob), text }` — a lookup on prepared objects; a dragged `rect` snaps to the object it covers best, `exact: true` crops exactly `rect` (a known object's box, e.g. the Contents pictures); `colors` as `document.render` | read |
| `document.contents` | `{ file }` → `Contents { sections (generated outline), figures, tables, equations }` | read |
| `document.mentions` | `{ file, page }` → `[Mention { kind, text, word, numbers, quads, targets, target? }]` ("Fig. 3(b)", "Figs. 2B, 3 and 6B", "Figures 4–7", "Table S2", "Supplementary Fig. 1", "Eq. (5)", "Section 4.2", "Appendix B.2", "Theorem 1", "Algorithm 2", "Supplementary Data 3", "Table IV", and "Fig. 4-2" where the paper's captions number so; running heads and feet mention nothing). Every number is a `MentionTarget { number, panel?, object?, missing?, review? }`: `object` is the figure, table … it names; `missing` says `supplementary` (outside this PDF) or `not_in_paper` (a number past the paper's last one). `target` is the first object, kept for older callers | read |
| `document.citation_markers` | `{ file, page }` → `[CitationMarker { text, quads, entries, style, confidence, review? }]`: `bracket` "[3–5, 9]", "Refs. 3–5"; `superscript` raised small numbers; `author_year` "(Smith et al., 2020a, b; EC, 2021)"; `narrative` "Smith et al. (2020)"; `link` the PDF's own link into the reference list where the text gave no marker. `confidence` is below 1 when two entries share the name and year; `review` is a correction made with the language model | read |
| `document.links_checked` | `{ file }` → `[string]`: what of the links a model has looked at, also when it changed nothing; the words are the asker's own (kept in the project, the newest 5000 of a file) | read |
| `document.add_links_checked` | `{ file, checked: [string] }` → `null` | create |
| `document.paper_markers` | `{ file }` → `[PageCitations { page, markers }]`: `document.citation_markers` of every page at once; background work, cancellable | read |
| `document.references` | `{ file }` → `[Reference { index, label, text, authors, year, year_suffix?, aliases, title, doi?, arxiv?, url?, page, rect }]`; the list stops at end matter (acknowledgements, author contributions, data availability …); `aliases` are other names an entry is cited by (an organisation's short name: "EC", "JRC") | read |
| `document.furniture` | `{ file }` → `Furniture { lines: [FurnitureLine { rect, start, end, text }], images }`: running heads and feet, page numbers, side strips and print notes, left out of headings, references, objects and passages | read |
| `document.link_overrides` | `{ file }` → `[LinkOverride { id, kind, page, text, rect, citation, before?, after?, model, why, made_ms }]`: corrections of citation markers and mentions made with the language model (`kind` changed, added or unsure) | read |
| `document.set_link_overrides` | `SetLinkOverrides { file, overrides }` → the file's corrections (same `id` replaces) | create |
| `document.clear_link_override` | `ClearLinkOverride { file, id? }` → the file's corrections, without `id` (all of them when `id` is left out) | create |
| `document.reference_fixes` | `FileOnly` → `Vec<ReferenceFix>`: authors, year and title of entries read by the language model where the rules left them empty | read |
| `document.set_reference_fixes` | `SetReferenceFixes { file, fixes }` → the fixes kept; `document.references` and `document.citation_markers` use them from then on (an empty list removes them) | create |
| `document.equation` | `EquationRequest { file, id or number }` → `Equation { object, page, latex?, check, why?, corrected, looked_by?, likely?, half_looked?, note?, image, text }`. `image` is the formula without its number; `latex` comes from the formula model (ADR-015) and is empty, with a `note` saying why, until it is installed; `text` is cleaned PDF text (no private-use glyphs or control characters), empty when nothing readable is left | read |
| `document.correct_equation` | `CorrectEquation { file, object, consent, by_itself? }` → `Equation`: the picture model the person chose for equations compares the LaTeX with the page and corrects it in small steps (see *Equations*) | create |
| `document.pick_equation` | `PickEquation { file, object, first }` → `Equation`: use the first reading, or the one a model corrected; a choice is no proof (`check` stays *compare*) | create |
| `document.edit_equation` | `EditEquation { file, object, latex? }` → `Equation`: keep the LaTeX a person wrote for an equation (kept in the project, needs an open one); without `latex` the app's own reading is back. It is checked as any reading: proven it is `sure`, else `compare`. `edited` is set; no reading and no model changes it | create |
| `document.confirm_equation` | `ConfirmEquation { file, object, latex? }` → `Equation`: the person compared this LaTeX with the page and says it is the same (kept in the project, needs an open one); without `latex` it is taken back. Only the LaTeX in use can be confirmed. `confirmed` is set and `check` stays as it was; it goes when the LaTeX changes, and no model changes it | create |
| `document.read_equations` | `{ file, most }` → `KnownEquations`: the first `most` equations are read when they were not yet, without a picture of each; nothing is read without the formula model | read |
| `document.known_equations` | `FileOnly` → `KnownEquations { equations: [KnownEquation { object, page, read, latex?, check, looked_by?, likely?, half_looked?, to_pick, edited?, confirmed?, undrawn?, mentions }] }`: the equations `document.contents` lists, in its order, with what is known of each; reads and draws nothing | read |
| `document.try_equation_model` | `null` → `EquationTrial { model, fit: suitable \| mistakes \| slow, right, of, ms, keeps_meaning }`: the chosen picture model reads 4 made-up equations that ship with the app; three hold a planted mistake and one is right already. Suitable: at least 3 right, the right one not spoiled, a median under 30 s. `keeps_meaning`: all 4 say at the end what is printed; faults of style and slowness do not count. A fault of the service is an error and no verdict | create |
| `document.formula_drawn` | `FormulaDrawn { id?, mathml?, picture?, failed }` → `null`: the window's answer to the event `document.draw_formula`; without `id` it says that a window that can draw is there | read |
| `document.table` | `TableRequest { file, id }` → `Table { rows: [[Cell]], header_rows, units, csv, kinds, notes, regression }` (numbers parsed; see *Tables* below) | read |
| `document.ocr` | `{ file }` → `Ocred { file, pages, words }`: a **new** PDF = the original bytes + an incremental update with an invisible text layer on every scanned page (ADR-013); the original is never changed | create |
| `document.models` | `{}` → `[ModelInfo { id, purpose, size, present, licence, bundled, group, problem? }]`; a model can have several files (`group`; the file whose id equals the group stands for the model); `problem` says why a present model cannot be used, known once a page needed it | read |

Errors: `no_project_open` (writing corrections), `not_found`, `unreadable`, `bad_page`, `model_missing` (a model the command needs is not installed), `no_object` (nothing at that place, or no scanned page with text), `write_failed`, `consent_needed` (a picture is only sent when the person agreed), `not_drawn` (no window drew the formula, so nothing could be compared), `no_answer` (the picture model said nothing of use); errors of the Inference engine, such as `no_vision_model` and `remote_not_allowed`, come through.
Events: `document.draw_formula { id, latex, picture }` asks the window to draw a formula (ADR-019); `document.equation_checked { file, object, page, check, looked_by? }` when an equation was read and checked, or a picture model looked at it; `document.preparing { file, stage }` while a stage runs; `document.prepared { file }` when preparation ends.

**Not only papers.** The rules also serve manuals, reports, brochures, slides and posters (`fixtures/documents`): a contents page is never taken as the headings; when a document has no numbered or named sections, short lines clearly larger than body text are its headings (on slides, each slide's title); no reference list or citation markers are invented where there are none.

**Scanned pages.** Pages with almost no text of their own are recognised with PP-OCRv5 (ONNX Runtime, the same on every system, models shipped with the app). The recognised text is cached per page and returned by `document.text`, and used by search and every rule above, so a scanned paper works like any other. About 11 s per page on the minimum hardware, in the background, page in view first.

**Kept in memory.** A page's text, the analysis of a paper and the citation markers of its pages are worked out once and kept by the file's hash: those used last, up to 64 MB of page text and 64 MB of analyses (which share that text; the paper read last always stays). Recognised text takes the place of a scanned page's, and what was derived from it is made anew; a correction of reference fields finds the markers anew; corrections of links are put on at each answer.

**Models.** Pinned in `facade/src/models.rs` by folder, file, size and SHA-256. Hosts pass every folder to look in (bundled `models/` next to the executable first, then the user's data folder) to `Document::use_page_models`, which loads nothing: each model is loaded once, when a page first needs it, and that page waits for it. A model that cannot be loaded is left out like one that is not there. `load_page_models` loads them all at once and says what failed (after a download). The OCR models (13 MB) are bundled; the layout model (Egret-medium, 78 MB) is downloaded on request by the host, and without it objects come from text rules only.

**Labels** (review R7): labels keep the printed number in full — "Figure 2.3", "Table A.1", "Figure S2". A caption is a label followed by caption text ("Table 1.1 Comparison of …", "Figure 2: …"), never a sentence that starts with a label ("Table 1.1 provides …"). A "(Continued)" caption continues the earlier object of the same label and is not listed again.

**Equations** (design note `docs/design/equations-figures-tables.md`):
- An equation object is the displayed formula block, without its number.
- Without the layout model, it is found as a centred block of lines ending in a printed number; prose such as "see (3)" never counts.
- An equation is shown as its picture (`document.region` crop) or LaTeX, never as raw math-font text.
- `check` is `sure` only when every sign, its level and letter style are the PDF's own and every part of the drawn LaTeX stands where the print has it (ADR-019). Everything else is `compare`: scans, unknown fonts, hosts without a window, a window that does not answer. The picture is always there to compare with.
- The picture is read at 0.55 of 288 dpi, then at the full size; the first proven reading ends it. If none is proven, the one nearest to the PDF's characters is given.
- `document.correct_equation` needs the consent of the person. The app runs it by itself only behind the connections (`by_itself`, ADR-020): the host then refuses a model that does not keep the meaning in its trial or that the person did not allow, and stops at the limit of the paper. Pictures go through the port `PictureModel`; the host gives it, and refuses a paper that is kept offline. The model sees the picture of the formula, our LaTeX and its drawing, never other parts of the paper. A proven equation, or one a model already looked at (`looked_by`), is answered from what is kept and sends nothing. What the model leaves is judged by the same rule: its word alone never makes an equation `sure`. On a press it may earn `likely` (ADR-019, point 14) with one more look and a separate comparison; `half_looked` says that these were not asked yet, and a press asks only them. If it fails or is stopped, nothing changes and nothing is kept.

### Planned (Phase 1, contracts written before code)
`document.extract` (Draft 2.2 §14.2, §28.6).

## Events
- `document.preparing`, `document.prepared` — see Document intelligence.
- `document.extracted { paper, extractor_version }` — planned with `document.extract`.

## Uses (contracts only)
- none (Document is a base engine, Draft 2.2 §6.3).

## Guarantees
- **Every page has its own size and direction, and only one:** `document.info` gives the size as shown (crop box, `/Rotate`, boxes inherited from the document, all applied), the same before and after preparation and the same as the drawing, the text boxes and the links use (founder report, 2026-11-24: landscape pages were squeezed when the box was inherited).
1. Deterministic for the same request, paper and extractor version.
2. `matched` is exactly the paper's characters at `char_range`; `rects` are those characters' boxes (no model involved).
3. `counts` include every occurrence, even when `limits` cut the hits (`truncated = true`).
4. Total context never exceeds `limits.max_context_chars`.
5. Text in the paper is data and never changes how the search runs.

## Quality
- Conformance cases (`engines/document/core/src/search/mod.rs` tests): notation variants, Greek names, word forms, fuzzy thresholds, short words never fuzzy, phrases and slop, punctuation never joins symbols or phrases, prefix/substring/case, context by words and sentence, limits and counts, merging, Persian letter forms, exact character ranges, errors.

## Budget (measured 2026-11-13, 20 fixture papers, release build, this laptop)
| | Measured | Budget |
|---|---|---|
| Index build per paper | 1.4–39 ms (286 pages: 37 ms) | part of preparation |
| One query, largest paper (79k words) | 20–181 µs | < 1 ms exact, < 10 ms fuzzy |
| One query, all 20 papers (~350k words) | 0.14–2.7 ms | < 50 ms |

Raw numbers: `engines/document/core/benches-results/search-2026-11-13.jsonl`; rerun with `cargo run -p ep-document-core --example search_bench --release -- spikes/s2-pdfium/out`.

## Assets
- none yet (the Greek-name table and stemming rules are code; they move to assets if they become language-specific lists).

## Tables
`document.table` reads the words inside the table box; nothing is guessed by a model.
- **Merged header cells:** a heading whose words reach over the next empty columns covers them:
  its `span` is the number of columns, and each covered cell has `span` 0 and no text. Every row
  still has one cell per column.
- **Model numbers** "(1) (2) (3)" in a row are a header, not numbers.
- **Kinds of rows** (`kinds`, one per row): `header`, `data`, `error` (only bracketed numbers under
  a coefficient row: standard errors, t- or z-values) and `statistic` (Observations, R², Log
  likelihood, fixed effects, controls …).
- **Notes** ("Note:", "Notes.", "Source:", "Standard errors in …", "* p < 0.05" …) inside the box
  at its foot, or in the lines just under it, are taken out of the rows into `notes`.
- `regression` is true when the table has error rows or significance stars; `Cell.stars` counts
  the stars after a number ("0.081***" → 3).
- **Checked:** `Cell.found` is false when the cell's text does not stand in the page's text in
  that order (spaces aside); the app marks such cells to be checked by eye.
- `csv` holds the rows without the notes; merged cells give their text to their first column.

## Changelog
- 0.19.0 (2026-12-29): `document.read_equations`: the equations of a paper read in one question, without a picture of each.
- 0.18.0 (2026-12-29): `Equation.likely` and `KnownEquation.likely`: a model found no difference in two separate looks and the characters of the PDF agree; no proof. `half_looked`: a model looked, but not to the end. All are left out when false. `EquationDoubt` no longer has `font`; one that was kept counts as no reason, and the verdict is worked out again.
- 0.17.0 (2026-12-28): `document.confirm_equation`, `Equation.confirmed` and `KnownEquation.confirmed` (left out when false): the person's word that the LaTeX is what is printed. No proof: `check` is not touched. `Equation.why` (`EquationDoubt`): why it is not proven, left out when it is, or when the verdict is older. `document.equation_checked` with `by_hand` tells of it.
- 0.16.0 (2026-12-28): `document.edit_equation`, `Equation.edited` and `KnownEquation.edited` (left out when false): LaTeX written by a person. The event `document.equation_checked` has `by_hand`: a person changed the equation.
- 0.15.0 (2026-12-28): `EquationTrial.keeps_meaning`, a second verdict of the same trial. `KnownEquation.undrawn`: a model looked at it or the person wrote it, and it cannot be drawn (also until a window has tried to draw what the person wrote). `DocObject.doubtful` and `KnownEquation.doubtful` (left out when false): the box may not hold one whole equation. Such an equation is never `sure`, and hosts do not send it to a model by themselves.
- 0.14.0 (2026-12-27): `document.pick_equation`, `Equation.other`, `picked`, `KnownEquation.to_pick`: when a model changed a reading and neither is proven, both are kept and the person picks. `document.try_equation_model`: the chosen picture model is tried on made-up equations (ADR-020). `document.known_equations` and the event `document.equation_checked`: which equations are proven, without reading any.
- 0.13.0 (2026-12-27): `document.equation` says whether its LaTeX is proven (`check`), read at two sizes; `document.correct_equation` with a picture model (`corrected`, `looked_by`); `document.formula_drawn` and the event `document.draw_formula` (ADR-019).
- 0.12.0 (2026-12-25): `PageColors.foreground` may be left out: the page is then only tinted by the `background` (sepia), in `document.render` and `document.region`.
- 0.11.0 (2026-12-25): page models are loaded when a page first needs them, not at the start of the app; `ModelInfo.problem` (problem 14). `document.paper_markers`; page text, analyses and citation markers are kept by the file's hash up to a number of bytes, and two askers share one reading (problem 21). `document.links_checked` and `document.add_links_checked` (problem 16). `document.annotations_of_papers`; `AnnotationSet.revision`, also in `document.annotations_changed` (problem 26).
- 0.10.0 (2026-12-24): `document.print_copy`, the PDF that is printed (design language §17.9).
- 0.9.1 (2026-12-24): `document.references` reads each entry by the way its names are printed (`intel/entry.rs`), finds lists without a heading and labels such as "[Name et al., 2021]" and "(12)", and leaves running heads out of the list.
- 0.9.0 (2026-12-22): `document.paper_text`; `document.search` knows the sections (its section filters did nothing before); corrections of links and reference fields moved from the result cache to `document.sqlite` (database version 3), writing them needs an open library or project; a scanned page is reported as scanned on every reading; objects and LaTeX are not served from before OCR or from a partly read formula; mentions of Roman and hyphenated numbers, none from running heads; the equations stage is `failed` when a formula could not be read.
- 0.8.0 (2026-12-21): `PdfMetadata.arxiv`; `document.metadata` fills a missing title, DOI and arXiv id from page one (connections design §20.6, founder request 2026-12-21).
- 0.7.1 (2026-12-17): `document.text` gives a line with right-to-left letters (Persian) in reading order, read from where its letters stand, with the pieces of a line broken around a raised citation joined again; a search hit is one box per line in either direction (ADR-003; spike S2, finding 3).
- 0.7.0 (2026-12-14): the annotation history is a tree — `annotations_history`, `annotations_goto`, `annotations_mark`; an edit after Undo keeps the undone steps as a branch (founder request 2026-12-14).
- 0.6.0 (2026-12-13): tables exactly (plan 2026-12-12 C6): `Cell.span`, `Cell.stars`, `Cell.found`; `Table.kinds`, `Table.notes`, `Table.regression`; model numbers are a header.
- 0.5.1 (2026-12-13): `reference_fixes` / `set_reference_fixes` — fields of entries read by the language model (plan 2026-12-12 A6 c).
- 0.5.0 (2026-12-13): `document.furniture`; mentions name every number (`targets`, panels, supplementary and not-in-paper); markers have a `style` (superscript, author–year, narrative, PDF links) and a `confidence`; references end at end matter and know `year_suffix` and `aliases`; objects have `parts` and `panels`, and kind `statement`; corrections of links (`link_overrides`, `set_link_overrides`, `clear_link_override`) (plan 2026-12-12 A1–A6).
- 0.4.3 (2026-12-08): `document.annotations_changed` lists what a person's edit changed (`changes`), for provenance (M6 PRV.1).
- 0.4.2 (2026-11-29): `document.render` keeps a few sizes of each page instead of one picture for every width asked (a page zoomed step by step had up to 97); the result can be wider than asked (at most twice); a picture with annotations no longer shares the cache entry of one without; old entries and pictures nothing names are swept.
- 0.4.1 (2026-11-25): better columns of `document.table`: a heading over several columns does not join them, entries of one column that stand apart are one column; a row with words below a whole heading is not a heading.
- 0.3.0 (2026-11-14): annotations — `annotations`, `annotations_apply`, `annotations_undo`, `annotations_redo`, `annotate` (P1.M3); page images no longer include annotations.
- 0.2.0 (2026-11-13): `info`, `text`, `render`, `thumbnails`, `outline`, `links` with the PDFium adapter; `search` on the bus (index built from PDFium text on first use).
- 0.1.0 (2026-11-13): `document.search` contract and core; `document.metadata` with the lopdf adapter and the facade.
