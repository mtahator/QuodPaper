# Project map

The short memory of the project: what exists, how it works, where it lives, what went wrong before. It is made to be **searched, not read**.

- `cargo xtask topics` lists every topic with its search words; `cargo xtask topics search` prints one and what it connects to.
- `cargo xtask topics --changed` prints the topics a change touches, what to read with them, and the checks to run.
- Without the tool: `grep -n -i "tags:.*zoom" docs/project-map.md`.

How to work with it:
1. Find the topic. Read it, the contract or note it names, and the topics under `connects:`, so the parts stay consistent.
2. Follow the recipes under `practice:` (`docs/best-practices.md`, `cargo xtask practices <recipe>`): they say what to do every time for a page, a pop-up, a dialog, a command, an engine, a bug, a release …
3. Write a new best practice under its own topic (`best:`), and in the recipe when it holds for every thing of that kind, with the test that proves it; write that test and see it fail once.
4. Run the checks of the changed topics. `cargo xtask release` runs everything and builds the installer only when all of it passes; CI runs what needs no desktop.

Rules: one topic = one `## #tag`, with `tags:`, `connects:`, `practice:`, `best:` (each names its test) and `check:`. The details stay in the contracts, ADRs and design notes. A change that makes a line wrong updates it in the same commit. `cargo test -p xtask` checks paths, connections and tests.

---

## #start Where to begin
tags: overview, layout, rules, plan, milestones, status
connects: #commands #git #bus
practice: command engine bug
- Governing plan: `../ElectroPaper-Lab-Plan.md` (Draft 2.2); phases and milestone status: `../plans/phase-1-reader-mvp.md`.
- Order of work: docs first (plan, contract, ADR, design note), then code, then tests.
- Layers: `foundation/` → `engines/<name>/{contract,core,adapters,facade}` → `hosts/` → `ui/`. Engines know each other only through contracts, over the bus (`cargo xtask arch-check`).
- The engines are composed on one bus in one place, `hosts/app` (`ep_app::App::builder`): the Reader, `ep` and `ep-mcp` say there what they need beyond the rest; tests give a data folder and a stand-in model.
- `ep-mcp` (`hosts/mcp`) offers the plain reads of the Workspace and Document engines and the tools of #orchestration, never Zotero or host paths; it deletes and records nothing, and gives out nothing the person keeps offline (`hosts/mcp/src/offline.rs`).
- best: a test composes the engines, and a reading host gets only the library ones — `test:every_engine_or_only_the_library_ones`
- best: what is kept offline is not given to an agent — `test:what_is_kept_offline_is_not_given_to_an_agent`
- best: an agent reading the library changes nothing another program keeps — `test:reading_changes_nothing_another_program_keeps`
- UI rules are binding: `docs/design/design-language.md`. Interface language is English only until Phase 3.
- Done: M1, M2, M3, MD, M4 (open M4 items in the plan). Running: M5 (#inference, #explain); from M6 already there: #knowledge (first slice).
- Planned, Stage E (founder request 2026-12-16): the **Connections** engine — papers linked by equations (normal forms and reductions), methods under other names in other fields, problems, data and sources, each edge typed and explained on hover, from Wikipedia knowledge packs (Core ~5,000 pages, then field packs) and always the cited sources; design `docs/design/connections-2026-12-16.md`, steps E0–E12 in `docs/design/plan-2026-12-12-m6-m8.md` §8b. Its topic is `#connections`.
- best: layers are checked by a tool, not by review — `test:clean_graph_passes` `test:breaking_the_engine_order_fails`
check: `cargo xtask arch-check`

## #commands Build, test, run
tags: build, cargo, test, lint, clippy, gen, e2e, installer
connects: #start #natives #git
practice: test release
- `cargo xtask fetch-natives <name…>` and `cargo xtask fetch-models` fill `.natives/`; `cargo xtask gen` writes schemas and TypeScript bindings; `cargo xtask arch-check` checks layering.
- Lint is `-D warnings`, clippy pedantic, unsafe forbidden; also `cargo machete` and `cargo deny check`.
- UI: `npm run build`/`lint` in `ui/`; design tokens only (a raw colour fails the lint).
- End-to-end: `node e2e/<suite>.mjs <reader.exe> <scratch> <out>`; a suite is a file of `e2e/` that calls `suite()` (#harness).
- Every check of a change: `cargo xtask check` (`--fast` while working), the one list (#harness).
- Test runs of the app set `EP_DATA_DIR` (own data, no single-instance).
- PDFs passed at launch open as papers (`hosts/reader/src-tauri/src/shell.rs`); each launch is logged with the files and the program that started the app (`foundation/os-windows/src/launch.rs`, `reader.jsonl`, message `launch`). The installer registers PDFs as `ElectroPaper.PDF` (the first working name, kept so the file type survives updates), a file type of its own (`tauri.conf.json`), not a shared "PDF document".
- best: what started the app is in its log — `test:the_program_that_started_the_tests_is_found`
- best: recipes are complete, proven and followed — `test:practices_are_complete_and_proven`
- best: the map stays true: paths, connections and tests it names exist — `test:project_map_is_current`
- best: run the checks of changed topics only (`cargo xtask topics --changed`); all of them before a push — `test:only_the_topics_of_changed_files_are_checked`
check: `cargo test -p xtask`

## #git Commits and history
tags: commit, push, hook, ci
connects: #start #commands
practice: release
- Remote `mtahator/QuodPaper` (public, renamed from `electrolab`; the private `mtahator/QuodLab` is ADR-018), branch `main`. Never skip the hooks (`--no-verify`).
- CI: Windows, Linux and macOS in full, each with its packages. A job "not acquired by a runner" is capacity: re-run it.
- best: an installer comes only from committed code that passed every check — `test:a_release_stops_at_the_first_failure` `test:every_suite_is_part_of_a_release`
- best: the product name lives in one place — `test:slug_and_templates`
check: `cargo deny check` · `cargo xtask practices`

## #bus Commands, events, streaming
tags: event log, chain broken, hash, bus, command, event, hub, cancel, progress, allowed-commands
connects: #inference #explain #search
practice: command
- A command is a typed handler (`foundation/bus/src/bus.rs`); partial results are hub events with the caller's id (`document.searching`, `inference.token`, `understanding.explaining`).
- The window may call only what `hosts/reader/src-tauri/allowed-commands.json` lists. Forgetting it is the usual "works in tests, fails in the app". `ui/reader/tests/allowed-commands.test.mjs` checks every command the window names.
- A call can carry its own id so the window can cancel it (`bus_cancel`).
- best: a cancelled call ends and says so — `test:cancel_stops_the_answer`
- best: the event log survives any number and any damage; large inputs are kept by size and hash — `test:any_number_survives_being_written_and_read` `test:two_programs_write_one_chain` `test:a_broken_log_is_kept_aside_and_work_goes_on` `test:large_inputs_are_recorded_by_size_and_hash`
- best: a key never stays in the event log, also not one an older version wrote; a crash meanwhile leaves one whole log (`foundation/events/src/clean.rs`) — `test:a_key_goes_from_any_segment_and_the_chain_holds` `test:a_crash_at_any_moment_leaves_one_whole_log` `test:damage_stays_to_be_seen_and_its_key_goes`
check: `cargo test -p ep-bus -p ep-events`

## #pdfium PDF engine and lanes
tags: pdfium, render, lane, priority, background, worker, slow
connects: #text #viewer #search #ocr
practice: engine fact longwork
- One PDFium worker thread per process, shared by every `PdfiumBackend` (two starts crashed). Two queues: interactive first, background second (`engines/document/adapters/pdfium/src/lib.rs`).
- Background work runs inside `ep_document_core::pdf::background(|| …)`.
- Cheap `sizes()` for layout; per-page `page_geom()`; the whole-document geometry is read in chunks of 4 pages.
- Why: previews and preparation once made a 759-page book wait 16–28 s. Rules R1–R8: `docs/design/review-2026-11-15-large-documents.md`.
- best: what the reader waits for goes before background work — `test:interactive_requests_go_before_background_work`
- best: bad files give typed errors, never a crash — `test:bad_input_is_typed_not_a_crash`
- Page pictures are kept in a few sizes, not one per width asked (rules: `engines/document/core/src/sizes.rs`; cache entry and daily sweep: `engines/document/facade/src/renders.rs`). Was wrong until 2026-11-29: zooming step by step stored up to 97 pictures of one page (1.9 GB of a 3.4 GB cache).
- best: what exists is used again; a picture is drawn only when no kept one is sharp enough — `test:zooming_step_by_step_keeps_a_few_sizes_of_a_page` `test:going_back_and_forth_between_two_zooms_draws_nothing_new` `test:a_page_is_kept_in_a_few_sizes_while_zooming`
- best: a reused picture is never less sharp than asked — `test:a_picture_is_never_narrower_than_asked_and_at_most_twice_as_wide`
- best: what nothing uses goes, what is used stays — `test:old_and_unused_pictures_are_swept_and_used_ones_stay` `test:only_old_unwanted_blobs_are_removed` `test:retain_keeps_what_is_wanted_and_drops_broken_entries`
check: `cargo test -p ep-document-adapter-pdfium` · `cargo test -p ep-document-core sizes` · `cargo test -p ep-document --test pdf`

## #pages Page sizes and directions
tags: page size, landscape, portrait, rotate, mediabox, cropbox, inherited, squeezed, stretched, mixed
connects: #pdfium #viewer #text #annotations #print
practice: fact panel
- One source: PDFium's own page box (`geom` in `engines/document/adapters/pdfium/src/lib.rs`), which applies crop box and inheritance; the fast sizes come from the same box. Drawing on the screen: `ui/reader/src/viewer/layout.ts`.
- Was wrong until 2026-11-24: a box inherited from the document was replaced by the turned size and turned again, only after preparation, so landscape pages were squeezed on reopening.
- best: two ways to get a fact are tested against each other, on every kind of input — `test:quick_sizes_and_full_geometry_agree`
- best: a fact does not change when background work finishes — `test:page_sizes_stay_the_same_after_preparation`
- best: a part that shows one document starts anew for another one — `test:thumbnails_keep_the_shape`
- best: a page's box, drawing and thumbnail have one shape, also in split view and after reopening — `test:pages_keep_their_own_shape`
check: `cargo test -p ep-document-adapter-pdfium` · `node e2e/pages.mjs <reader.exe> <scratch> <out>`

## #text Page text and preparation
tags: text, analysis, preparation, stages, cache, single flight, persian, right-to-left, rtl, bidi, reading order
connects: #pdfium #search #ocr #labels #equations
practice: fact longwork
- One text extraction per page shared by search, preparation and the text layer; one analysis per file at a time (`engines/document/facade/src/intel.rs`).
- A whole paper's text is one command, `document.paper_text` (`engines/document/facade/src/paper.rs`): every page as `document.text` gives it, its source (PDF, OCR, unread scan), furniture as ranges, section headings. Positions are characters. `PaperPage::body` is a page without its furniture, every position kept. Do not rebuild it page by page.
- Stages: text → OCR → outline → objects → links → equations. "Prepared" is published before the slow equations stage too.
- Bump `INTEL_IMPL` when results change, or old caches are served.
- Right-to-left lines are read again from where their letters stand (`engines/document/core/src/rtl.rs`, ADR-003): PDFium gives most Persian words with their letters reversed, English inside them word by word from the right, both brackets as `)`, and ends a line around a raised citation. Anything that walks along a line (hit boxes, quads, the text layer) goes both ways.
- Was wrong until 2026-12-17: Persian text came in PDFium's order, so find, copy, quotes and passages of Persian papers were garbled. Passages indexed before keep the old text until the paper is indexed again.
- Page text, analyses and citation marks are kept in memory by the file's hash, up to a number of bytes, and two askers share one reading: `engines/document/facade/src/kept.rs`; `document.paper_markers` gives the marks of a whole paper — `test:a_page_is_read_once` `test:two_askers_share_one_run` `test:what_is_kept_has_a_limit`
- best: text is in reading order whatever its direction, with numbers, English and brackets inside — `test:right_to_left_text_is_read_in_logical_order` `test:numbers_and_english_in_a_persian_line_keep_their_order` `test:a_raised_citation_keeps_its_place_in_the_line` `test:persian_text_is_read_in_order_and_found`
- best: text can be selected on a large book at once — `test:text_selectable`
- best: a whole paper's text comes at once, with each page's source, furniture and the headings, and a new version once a page is recognised — `test:paper_text_gives_every_page_with_furniture_and_headings`
- best: a damaged page loses only itself; a list made while a page is unread is not kept as the paper's — `test:one_damaged_page_does_not_lose_the_others` `test:a_page_that_fails_does_not_cut_the_symbols_short_for_good`
- best: a file is answered the same however often it is read: a recognised page stays a scanned page, its objects are found again, a half-read formula is not kept, a broken preparation can run again — `test:a_scanned_page_stays_scanned_on_the_second_reading` `test:objects_are_found_again_once_a_page_was_recognised` `test:a_formula_read_in_part_is_not_kept` `test:a_preparation_that_broke_can_run_again`
- best: documents that are not papers get nothing academic invented — `test:non_academic_documents`
check: `cargo test -p ep-document --test intel` · `cargo test -p ep-document-core rtl` · `cargo test -p ep-document --test pdf`

## #search Search and the find bar
tags: search, find, ctrl+f, stream, hits, next, previous
connects: #text #viewer #bus #explain
practice: command longwork panel
- `document.search` streams: 12 pages a batch, nearest page first; a newer search in the same group cancels the old one.
- There is one search: Ctrl+F and the side panel share `ui/reader/src/viewer/find.ts`.
- User rule: results appear at once and the count grows; never wait for the whole run.
- best: hits arrive while the search runs — `test:find_streams`
- best: limits cut hits, never counts — `test:limits_cut_hits_but_not_counts`
- best: a hit is one box per line in either direction — `test:a_right_to_left_hit_is_one_rectangle_per_line`
- best: a section filter holds from the first search on (no partial results before the headings are known) — `test:search_leaves_the_reference_list_out_when_asked`
check: `cargo test -p ep-document-core search`

## #labels Captions, figure and table numbers
tags: caption, figure 2.3, label, contents, continued
connects: #text #equations #viewer
practice: fact
- The CAPTION rule in `engines/document/core/src/intel/layout.rs` takes multi-level numbers (2.3, A.1, S2, IV), rejects sentences and "(Continued)"; contents merge by label.
- Without the layout model, `caption_area()` finds the picture.
- best: a label keeps its printed number; a sentence is not a caption — `test:labels_keep_the_printed_number_and_sentences_are_not_captions`
check: `cargo test -p ep-document-core intel`

## #golden Measuring references, citations, mentions and boxes
tags: golden, labels, eval, baseline, intel-score, connections-score, precision, recall, citation styles, fixtures
connects: #text #labels #references #objects
practice: fact test data
- Hand-checked labels for four papers of four citation styles (numeric brackets, superscripts, author–year with year suffixes and corporate authors, the PDF's own links): `fixtures/golden/intel/*.toml`, papers listed in `fixtures/papers.toml`; two publishers refuse scripted downloads, so those two are copied by hand (`manual = true`).
- `cargo xtask eval [<set>…]` (`xtask/src/eval/`) is the one way quality is measured: sets `intel`, `connections`, `chat`, `explain`, `judges`, a report per set in `target/eval/`, compared with `fixtures/golden/baseline/<set>.toml` when there is one (none is committed yet: the golden papers were not at hand). How to add a set: the top of `xtask/src/eval/mod.rs`.
- `cargo xtask intel-score [--paper <name>]` (`eval intel`) runs `engines/document/facade/tests/intel_score.rs`, which writes the counts to `target/intel-score.json`; set `EP_MODELS_DIR` for the layout model. Baseline and how the labels were made: `docs/design/review-2026-12-12-intel.md`.
- Rule: a change to references, citation markers, mentions or figure/table boxes reports the score before and after (plan-2026-12-12-m6-m8.md §4.3).
- best: the scorer counts hits, misses and extras the same way for every measure — `test:the_scorer_counts_hits_misses_and_extras`
- Connections (Stage E0): `fixtures/golden/connections/methods.toml` (one method under its names in other fields, with the relation: equivalent, special case, generalisation, variant) and `pairs.toml` (fixture papers with the expected edge type, pairs that must not connect, and the two cross-field pairs of the design: BEM for Laplace ↔ steady heat conduction, POD ↔ PCA). `cargo xtask eval connections` (`xtask/src/eval/connections.rs`) reads the engine's `target/connections-methods.json` and `target/connections-pairs.json` (written by `node e2e/connections-fixtures.mjs`); without them the set is not measured.
- best: the connections golden sets name only known relations, edge types and fixture papers, and score as all misses without an engine — `test:connections_golden_sets_are_consistent` `test:connections_score_without_an_engine_is_all_misses` `test:connections_score_counts_relations_in_either_order` `test:connections_score_takes_the_strongest_edge_and_the_top_five`
- best: nothing expected and nothing found is no score, not a perfect one — `test:nothing_expected_and_nothing_found_is_not_a_perfect_score`
- best: a figure below its baseline fails the run; what was not measured fails it too and is never saved as a baseline — `test:a_figure_below_its_baseline_fails` `test:what_was_not_measured_is_said_and_not_saved` `test:a_set_that_was_not_measured_fails_the_command_unless_allowed`
- best: a set that reads a test's summary lines is held to the lines that test prints — `test:the_tests_still_print_the_lines_that_are_read`
check: `cargo test -p ep-document --test intel_score` · `cargo test -p xtask eval` · `cargo xtask eval`

## #links Citation markers, mentions and page furniture
tags: citation marker, superscript, author year, et al, 2020a, corporate author, pdf link, mention, figure 3b, supplementary, extended data, appendix, theorem, running head, page number, furniture
connects: #golden #labels #text #references
practice: fact
- Furniture (running heads and feet, page numbers, side strips, "Downloaded from …"): `engines/document/core/src/intel/furniture.rs`; left out of headings, references, objects and knowledge passages (blanked with spaces in `engines/knowledge/facade/src/digest.rs`, so offsets stay). `document.furniture` lists it.
- Markers: `engines/document/core/src/intel/mentions.rs` — brackets and "Refs.", raised small numbers from character boxes (not units, not author marks), author–year groups (year letters, several years, organisations by `Reference.aliases`, second author when two share a name), narrative "Smith et al. (2020)", then the PDF's own links (`add_link_markers`) fix a guess or add a marker. Names compare by `fold()` (accents and marks dropped).
- Mentions: every number is a `MentionTarget` with its panel; supplementary and past-the-last numbers say `missing`; a caption's own label is not a mention. The facade (`engines/document/facade/src/intel.rs`, `mentions()`) fills each target's object.
- References end at end matter (acknowledgements, data availability …) and know year letters and aliases: `engines/document/core/src/intel/references.rs`.
- Checking links stops when the paper is left and goes on from there the next time: `ui/reader/src/intel/once.ts`, `intel/review.ts`; what was checked is kept by the Document engine (`document.links_checked`) — `test:leaving_the_paper_stops_the_check` `test:leaving_the_paper_stops_its_review` `test:a_checked_paper_is_not_checked_again`
- best: running heads, page numbers and side strips are furniture — `test:headers_page_numbers_and_side_strips_are_furniture`
- best: author–year groups with year letters, organisations and second authors — `test:author_year_groups_with_letters_organisations_and_second_authors`
- best: raised small numbers are citations, units and affiliations are not — `test:raised_small_numbers_are_citations_but_units_and_affiliations_are_not`
- best: the PDF's own links confirm and add markers — `test:the_pdfs_own_links_confirm_and_add_markers`
- best: ranges, lists, panels and material outside the PDF — `test:ranges_lists_panels_and_material_outside_the_pdf`
- best: "Table IV" and, where the paper numbers so, "Fig. 4-2" meet their captions; running heads mention nothing — `test:mentions_meet_roman_and_hyphenated_numbers_and_skip_running_heads`
- Corrections made with the language model are the person's data: `document.sqlite`, table `correction` (`engines/document/facade/src/corrections.rs`), not the result cache.
- best: corrections made together are all kept and outlive the cache — `test:corrections_made_together_are_all_kept_and_outlive_the_cache` `test:corrections_found_in_the_cache_are_taken_over_once`
- best: end matter, year letters, organisations and broken DOIs — `test:end_matter_year_letters_organisations_and_broken_dois` `test:a_first_line_split_in_two_does_not_start_an_entry_below_it`
- best: pictures of one figure join it, logos and running-head pictures are furniture, a table the model missed is taken from under its caption — `test:panels_join_their_figure_and_logos_are_furniture`
- A caption and its figure on two pages (Nature prints a full-page figure after its caption): `engines/document/core/src/intel/facing.rs`, applied to the cached page objects by `page_objects` and `all_objects` in the facade; there too "Extended Data Fig. n" gets its label (number `EDn`).
- best: a caption alone on its page takes the figure of the next page, else of the page before; a sentence or a figure with its own drawing takes none — `test:a_caption_finds_its_figure_on_the_next_page` `test:a_caption_finds_its_figure_on_the_page_before` `test:a_figure_over_its_caption_and_a_sentence_take_no_other_page`
- best: Extended Data is found in the PDF, apart from supplementary figures — `test:an_extended_data_figure_has_its_label` `test:extended_data_is_kept_apart_from_supplementary_figures`
- best: furniture is blanked in passages and offsets stay — `test:furniture_is_blanked_and_offsets_stay`
- best: a mention naming several things shows them one at a time with arrows and ← / →, and says when one is not in this PDF (`ui/reader/src/intel/MentionPeek.tsx`, layout part `peek_range`) — `test:a mention steps through every thing it names, round at both ends` `test:the popover opens on the first thing in the paper; material outside it still gets an underline`
- The language model reviews links (plan A6): `understanding.review_links` in `engines/understanding/facade/src/links.rs` checks author–year, narrative and PDF-link markers (tasks `links.check`, `links.confirm`) and finds missed citations (`links.find`); corrections are Document link overrides (`document.set_link_overrides`), applied in `citation_markers` / `mentions`, undone with `document.clear_link_override`. Reader: `ui/reader/src/intel/review.ts` (runs after preparation; Settings → Chat → *Check links with the language model*), card footer in `Peek.tsx` (sparkles, reason, Undo / Keep), dashed underline when unsure.
- best: a link changes only when the model says so twice; a missed citation is kept only when the sentence has the entry's surname and year — `test:a_wrong_link_confirmed_twice_changes_and_a_missed_citation_is_added` `test:agreement_keeps_the_link_and_a_disputed_one_is_only_marked_unsure`
- best: a review stopped or failed midway keeps what it confirmed; "OK, but …" is not agreement — `test:a_confirmed_change_is_kept_when_a_later_question_fails` `test:an_ok_with_a_reservation_is_not_checked`
- best: an entry the rules could not read is read by the model, keeping only fields found in the entry, and they fill only empty fields — `test:an_entry_the_rules_could_not_read_is_read_and_only_what_is_in_it_is_kept` `test:read_fields_fill_only_what_the_rules_left_empty`
- best: a change must fit the name and year at the marker itself — `test:a_change_must_fit_the_words_at_the_marker_itself`; on the golden papers with the real model nothing gets worse — `test:review_score` (`cargo xtask intel-score --review`)
- best: corrections change, add and doubt markers, and Undo brings back what the rules found — `test:corrections_change_add_and_doubt_markers_and_go_with_undo`
check: `cargo test -p ep-document-core intel` · `cargo test -p ep-understanding --test links` · `cargo xtask intel-score`

## #equations Equations and LaTeX
tags: equation, latex, formula, pix2tex, katex, refinement
connects: #text #labels #models
practice: fact longwork ai
- Shown as pictures at once; LaTeX-OCR (optional, 170 MB) adds LaTeX in the background: `engines/document/adapters/onnx/src/formula.rs`, ADR `docs/adr/ADR-015-formula-recognition.md`.
- Resampling must match Pillow exactly, or the LaTeX changes.
- Where the equations are: `engines/document/core/src/intel/displayed.rs` finds them from the text alone (0.3.1), whole and with their numbers; `layout.rs` (`by_the_text`) joins this with the boxes of the page model. A box that may hold only a part is `doubtful`: never *Sure*, never sent by itself. Measured on made-up papers whose source is known: `spikes/s9-equation-boxes/`.
- A reading is checked against the page without a language model (ADR `docs/adr/ADR-019-checked-equations.md`): the rule is `engines/document/core/src/intel/equation/rule.rs`, two sizes and the choice `engines/document/facade/src/equations.rs`, the drawing by the window `engines/document/facade/src/drawing.rs` and `ui/reader/src/intel/formula-drawing.ts`. Measurements: `spikes/s8-equation-loop/RESULTS.md`.
- What is not proven can be corrected by a picture model the person chose, on request and with consent: the loop is `engines/document/core/src/intel/equation/correct.rs`, the command `engines/document/facade/src/seer.rs`, the way to the model `hosts/app/src/equations.rs` and `engines/inference/facade/src/see.rs`, the card `ui/reader/src/intel/CheckWithModel.tsx`. More rounds and pictures of every part were tried and gave nothing. *Likely right*, the mark between *Not proven* and *Sure*, is earned in `engines/document/core/src/intel/equation/likely.rs` (test: `only_a_clear_yes_counts`).
- Is the chosen model fit for this? `document.try_equation_model` gives it four made-up equations (`engines/document/facade/src/trial.rs`, ADR `docs/adr/ADR-020-one-service-for-all-work.md`); the result is kept with the model (`EquationsCheck`), a fault of the service is no result. A second verdict, `keeps_meaning`, says whether it is good enough for connections.
- best: a model is good enough for connections only when every made-up equation keeps its meaning; style and speed do not count — `test:for_the_connections_style_may_differ_and_meaning_may_not` `test:how_a_formula_is_set_is_not_its_meaning`
- Many at once (0.3.1): Contents → Equations, `ui/reader/src/intel/EquationList.tsx`; the order of the work is `intel/enhance-plan.ts` (read here first, ask once, look one by one), the state by paper `intel/enhance.ts`. A reading a model changed without proof is kept beside the first one, and the person picks (`intel/PickReading.tsx`, `document.pick_equation`).
- Comparing (0.3.1): the sign beside a number in the list goes to the equation, rings it and opens the card clear of it (`show` in `ui/reader/src/viewer/Viewer.tsx`); the card shows the page and the reading in the app's own MathML (`intel/AsRead.tsx`). Looking proves nothing: the mark stays as it was.
- By hand (0.3.1): `intel/equation-menu.ts` is the menu of an equation in the list and on the page; `intel/EditLatex.tsx` edits its LaTeX; `engines/document/facade/src/edits.rs` keeps it apart from the readings, found again by its place on the page, and judges it by the same rule. The tick in the card is the person's word for the LaTeX on screen and no proof (`engines/document/facade/src/confirms.rs`). Connections use an edited equation that can be drawn, and say so when it is not proven — `test:proven_ones_and_those_a_model_or_a_person_looked_at_are_used`.
- Which model equations go to: `equationModel` in `ui/reader/src/shell/where-models.ts` (*none*, *off*, *offered*, or chosen).
- best: what the person confirmed holds for that LaTeX only, survives a restart, is never sent to a model and never called proven — `test:what_a_person_confirms_is_their_word_and_no_proof`
- best: *Not proven* says why, and a newer rule judges what a model made again without asking it again — `test:it_says_why_it_is_not_proven` `test:what_a_model_made_under_an_older_rule_is_judged_again_and_not_asked_again`
- best: of two readings that are not proven the person picks, and a pick is no proof — `test:the_first_reading_is_kept_and_the_person_picks`
- best: *Enhance* asks once with the number that is left, a stop keeps what is done, and a limit ends it — `test:what was never read is read first, and only the rest is asked about` `test:without a yes nothing is sent` `test:a stop keeps what is done, and a new start goes on from there` `test:one fault leaves the others, three in a row or the limit end it`
- best: a picture is sent only with consent and to the model the person chose, and an equation costs once — `test:a_picture_goes_out_only_with_consent_and_once` `test:a_model_that_fails_changes_nothing` `test:equations_go_only_where_the_person_sent_them` `test:a_paper_kept_offline_never_reaches_a_service`
- best: only a proven reading is called sure; a scan or a silent window never is — `test:only_the_same_signs_in_the_same_picture_are_sure` `test:a_scan_is_never_sure_and_an_unknown_font_may_be` `test:the_fonts_of_newtx_are_known_by_name_or_by_character` `test:letters_that_changed_places_are_noticed` `test:a_silent_window_leaves_the_check_open`
- best: an equation is shown whole — `test:equations_are_whole`
- best: the LaTeX equals the reference implementation's — `test:same_latex_as_the_reference_on_the_spike_crops`
- Copying LaTeX (0.3.1) is never held up: `ui/reader/src/intel/copy-latex.ts` for the menu and the card, what it says is `intel/copy-latex-says.ts`. After *Enhance* the clipboard stays as it was.
- best: a copy says whether it is proven and offers what can be done; only a proven result is called better — `test:a proven formula is only said to be copied` `test:an unproven one says so, and offers what can be done` `test:only a proven result is called better`
check: `node e2e/enhance-paper.mjs <reader.exe> <scratch> <out>` · `node e2e/enhance.mjs <reader.exe> <scratch> <out>` · `cargo test -p ep-document-core equation` · `cargo test -p ep-app equations` · `node e2e/equations.mjs <reader.exe> <scratch> <out>` · `node e2e/service.mjs <reader.exe> <scratch> <out>` · `cargo test -p ep-document --lib equations` · `cargo test -p ep-document-adapter-onnx`

## #ocr Scanned pages
tags: ocr, ppocr, scan, unlimited-ocr, oxr, english
connects: #text #models #natives
practice: fact file
- PP-OCRv5 on ONNX Runtime, shipped, offline, same on every device: `docs/adr/ADR-013-open-offline-ocr.md`. Only English is tested and promised.
- Tried and not used: OXR (`docs/adr/ADR-016-oxr-page-parser.md`), Unlimited-OCR Q4_K_M (`docs/adr/ADR-017-unlimited-ocr.md`).
- Compare another OCR on the same pages: the ignored test `ocr_bench` in `engines/document/facade/tests/intel.rs`.
- best: a scanned page becomes searchable, the scan is kept — `test:ocr_makes_a_scanned_page_searchable`
check: `cargo test -p ep-document --test intel ocr_makes`

## #models Optional models and settings
tags: model, download, settings, install, egret, group
connects: #equations #ocr #inference #natives
practice: file setting
- Page models: `engines/document/facade/src/models.rs` (`group_of`; the host downloads and removes a whole group, pinned by SHA-256).
- Layout (Egret-medium) and LaTeX-OCR are optional: asked by the first-run setup, changed in Settings.
- Every download uses the one `curl` of `hosts/reader/src-tauri/src/curl.rs`; when it is missing the app says how to install it.
- Connect a service: three steps used by the setup and by Settings (`ui/reader/src/shell/ConnectService.tsx`; what a refusal means, `connect.ts`); every way into Settings names its page (`openSettings` in `settings-page.ts`); the guide `SetupGuide.tsx` = `docs/guides/set-up-ai.md`.
- best: a wrong key, no credit and a model that does not answer are said in plain words, and leaving half-way keeps nothing — `test:a_wrong_key_is_said_in_plain_words`, `test:leaving_half_way_keeps_nothing`
- Downloads can be stopped, continued and deleted: `hosts/reader/src-tauri/src/downloads.rs`, `ui/reader/src/downloads/` (`docs/design/first-run-setup.md`, Downloads).
- best: a stopped download goes on from what is there, and only models in the app's own folder are deleted — `test:an_unfinished_model_is_found_with_what_is_here` `test:only_models_in_the_apps_own_folder_are_deleted`
- best: downloads use this system's curl, and a missing one is explained — `test:downloads_use_this_system_s_curl` `test:a_missing_curl_says_how_to_get_it`
- Language models: #inference.
- best: without an optional model the app still works and offers it — `test:no_model_offer_and_text_links`
check: `node e2e/intel.mjs <reader.exe> <scratch> <out>` · `node e2e/connect.mjs <reader.exe> <scratch> <out>`

## #updates New versions and About
tags: update, updater, new version, release, signature, key, about, notice, check for updates
connects: #models #layout #natives
practice: setting release
- Design and reasons: `docs/design/updates-2026-12-26.md`; design language §17.23.
- Host: `hosts/reader/src-tauri/src/update.rs` (list of releases, choice, signature), `package` and `install` in `src/system/` for each system; public key `update-key.pub` (empty: versions are offered with their page only).
- Window: `ui/reader/src/updates/` (`schedule.ts` decides, `state.ts`, `UpdateNotice.tsx`, `About.tsx`).
- Release: `.github/scripts/sign-packages.sh` signs; it stops the release when the key is not the one the app knows.
- best: only the signed file under its own name is installed — `test:only_the_signed_file_under_its_own_name_is_accepted` `test:a_package_of_another_key_is_refused`
- best: only a stand-in on this computer replaces GitHub — `test:only_a_stand_in_on_this_computer_replaces_github`
- best: it looks at most once a day, *Later* is kept, and switched off it asks nothing — `test:it_looks_once_a_day_and_later_is_kept` `test:switched_off_it_asks_nothing`
- best: one press replaces the app and the library stays whole — `test:one_press_replaces_the_program_and_starts_it` `test:the_library_is_whole_after_it`
check: `node e2e/new-version.mjs <reader.exe> <scratch> <out>` · `cargo test -p ep-reader update`

## #natives Native libraries
tags: natives, onnxruntime, nuget, llama.cpp, pdfium, dll
connects: #models #ocr #inference #commands
practice: file release
- `natives.toml` pins URL and SHA-256; `xtask/src/natives.rs` unpacks; a `files` map copies chosen files out of a package.
- ONNX Runtime comes from NuGet: its GitHub releases went offline on 2026-11-17.
- `chrono` (through pdfium-render) is an accepted "unmaintained" advisory in `deny.toml`.
- The Visual C++ runtime ships with the Windows app: `fetch-natives vc-runtime` copies it from Visual Studio, `cargo xtask package-check <installed folder>` refuses an app without it (`xtask/src/vc_runtime.rs`; design `docs/design/install-2026-12-22.md`).
- `cargo xtask tools` packs `ep`, `ep-mcp` and PDFium for a release (`xtask/src/tools.rs`).
- best: an installed app brings the runtime it names — `test:an_installed_app_brings_the_runtime_it_names` `test:the_newest_runtime_is_chosen_by_number`
- best: the tools come with what they load — `test:the_tools_come_with_what_they_load`
- best: operating system code stays in its adapters — `test:finds_cfg_and_std_os`
check: `cargo test -p xtask` · `cargo xtask fetch-natives pdfium onnxruntime llama-cpp-vulkan vc-runtime`

## #viewer Pages, previews, zoom, motion
tags: viewer, scroll, zoom, pinch, touch, preview, thumb, restore, sepia, paper colour
connects: #pdfium #annotations #search #explain
practice: page longwork fact
- `ui/reader/src/viewer/Viewer.tsx`; previews ±40 pages in the background lane (`previews.ts`), two interactive and two background slots (`queue.ts`).
- Nothing is blurred or faded: a page shows its small picture, then the sharp one in its place. Every picture of a page comes from the engine in the colours of the paper (`pageColors()` → `PageColors`; sepia has no ink, so it only tints), and pictures are kept per file and colours (`previewKey`). Never colour a page with CSS: a picture that misses it flashes white.
- `ui/reader/src/viewer/rest.ts`: while the paper moves only pictures are made; words, links and marks wait until it rests (90 ms), and a page that flies by is not drawn sharp.
- Zoom keeps the point under the pointer; pinch on touchpad (Ctrl+wheel) and touch. `ui/reader/src/viewer/zoom.ts` tells a pinch from Ctrl with a wheel and refuses the browser's zoom of the interface. The window must let the pinch through: `zoom_hotkeys_enabled` in `hosts/reader/src-tauri/src/main.rs`; until 2026-12-23 it was off and Windows dropped every touchpad pinch, which wheel events sent by a test do not show. Touch laptops are always supported (design language §17.8).
- `.link-layer` must not take pointer events, or highlighting breaks. Restoring a place waits for the layout (`restoreTo`).
- best: zoom keeps the point under the pointer — `test:wheel_zoom_at_pointer` `test:pinch_zoom_touchpad` `test:pinch_zoom_touch_screen` `test:a_touchpad_pinch_follows_the_fingers` `test:the_window_lets_pinches_through`
- best: a page has the colour of its paper from the first picture — `test:a_page_has_its_colour_from_its_first_picture` `test:a_paper_without_ink_only_tints_the_page`
- best: only pictures are made while the paper moves — `test:side work waits until the paper rests` `test:no_long_task_while_scrolling` `test:no_page_is_blank_while_scrolling`
- best: sharp and selectable soon after the hand rests, at once for a page seen before — `test:sharp_soon_after_the_scroll` `test:words_soon_after_the_scroll` `test:a_page_seen_before_is_sharp_at_once`
- best: nothing covers the text — `test:text_not_covered`
- best: pages are kept by their number; scrolling, zooming and a new window size never make them anew — `test:a_selection_survives_scrolling`
check: `node e2e/large.mjs <reader.exe> <scratch> <out>` · `npm run lint` · `node e2e/reader.mjs <reader.exe> <scratch> <out>` · `node e2e/perf.mjs <reader.exe> <scratch> <out>` · `node e2e/scroll.mjs <reader.exe> <scratch> <out>`

## #selection Selecting and copying text
tags: select, selection, copy, blue, text layer, caret, font
connects: #viewer #annotations #text #explain
practice: fact test
- Invisible words over the drawing (`ui/reader/src/viewer/Page.tsx`) are fitted to the printed word with a horizontal scale (`ui/reader/src/viewer/textfit.ts`); they only find letters under the pointer.
- The blue bands are drawn from the engine's character boxes (`selectionRows` in `ui/reader/src/annotations/geometry.ts`); the browser's own selection colour is off.
- Each word takes its own direction (`dir="auto"`): in a left-to-right span the browser put the start of a Persian word at its left edge, so a drag from the right of a line skipped the first word.
- Was wrong until 2026-11-24: interface font never fitted, heights not updated on zoom, copy took whole words.
- best: what is blue is what is copied, letter for letter — `test:blue_is_what_is_copied`
- best: words are fitted to print at every zoom — `test:words_fit_the_print` `test:words_fit_after_zoom`
- best: the pointer finds the printed letter — `test:pointer_finds_the_letter`
- best: a drag that begins or ends over an empty place takes the letter printed nearest (`ui/reader/src/viewer/caret.ts`), not a word the browser finds elsewhere on the page — `test:a_drag_over_an_equation_stays_in_it`
- best: a drag across Persian words copies them in reading order — `test:a_persian_selection_copies_in_reading_order`
- best: pages are kept by their number; scrolling, zooming and a new window size never make them anew — `test:a_selection_survives_scrolling`
check: `node e2e/selection.mjs <reader.exe> <scratch> <out>`

## #annotations Highlights, notes, selection bar
tags: highlight, annotation, comment, selection bar, notes, undo
connects: #viewer #explain
practice: popup panel data
- Selection as character ranges: `ui/reader/src/annotations/selection.ts`; the bar: `ui/reader/src/annotations/SelectionBar.tsx`; saving into the PDF: ADR `docs/adr/ADR-006-annotation-model-and-writer.md`.
- Notes and "Add to notes" chips: `ui/reader/src/notes/state.ts`. A quote waits in `ui/reader/src/notes/quotes.ts` until the notes editor of its paper takes it, once. Until 2026-12-17 the last quote stayed in a signal and every editor that opened (the panel closed and opened, another paper and back) added it again.
- Keys pressed in the page go to the page only when `pageTakes` (`ui/reader/src/viewer/keys.ts`) says so: a comment, reply or free text keeps typing and caret keys (as `fieldKeeps` in `ui/kit/src/keymap.ts`), a focused button keeps Space. Until 2026-12-17 the page took Space, Home, End and the page keys from a comment being typed.
- Commands (keys, the palette, the More menu) act on the paper on screen, `paperOnScreen()` in `ui/reader/src/shell/session.ts`: none behind the Library. A mark's card closes when its paper is no longer shown in a pane (`papersShown()`) and a peek card when another paper comes on screen (`App.tsx`), so Delete never removes a mark nobody sees. Until 2026-12-17 they acted on the active tab behind the Library (Ctrl+Z undid a highlight unseen, Ctrl+P printed the hidden book), and Delete removed a mark picked in a tab left behind.
- Which set of marks is the newest is decided by its `revision` (`ui/reader/src/annotations/current.ts`): the answer of a change is used, and only a change made elsewhere is read — `test:a_mark_is_one_call` `test:a_mark_made_elsewhere_is_seen`
- best: a mark is stored at once and survives a restart — `test:annotations_after_restart`
- best: a field in the page keeps its keys — `test:a_field_in_the_page_keeps_its_keys`
- best: a comment is stored after a pause and when its card closes, however it closes (`ui/reader/src/annotations/draft.ts`); until 2026-12-17 only on leaving the field, so Esc lost it — `test:a_comment_is_kept_when_the_card_closes`
- best: a failed edit changes nothing — `test:failed_edit_changes_nothing`
- best: a quote goes into the notes once — `test:a_quote_goes_into_the_notes_once`
- best: commands act on the paper on screen — `test:commands_act_on_the_paper_on_screen`
check: `node e2e/annotations.mjs <reader.exe> <scratch> <out>`

## #notes-writing Writing notes: formatting, formulas, hints, Continue
tags: notes, markdown, writing help, cheat sheet, notes history, earlier versions, restore, formula, math, latex, mathml, hint, autocomplete, continue, suggestion, ghost text, task list, checkbox, numbered list, code block, syntax highlighting, copy code, table, table editor, toolbar, formula card, spreadsheet
connects: #annotations #explain
practice: popup data
- Design: `docs/design/notes-writing.md`; contract: `engines/understanding/CONTRACT.md` (`math_markup`, `math_words`, `continue_notes`).
- LaTeX to MathML in Rust: `engines/understanding/core/src/mathml.rs`; hints and Continue: `engines/understanding/facade/src/notes.rs`.
- Editor: `ui/reader/src/notes/NotesEditor.tsx`; what is seen: `notes/live.ts` (hidden signs, widgets, keys); commands without the window: `notes/format.ts`; the buttons: `notes/NotesBar.tsx`, what they act on: `notes/target.ts`; tables written in their cells: `notes/tables.tsx` (the text of a table: `text/table.ts`); cards for a formula, a link, a new table: `notes/NotesCards.tsx`; `notes/math.ts` (drawn formulas, hints), `notes/continue.ts` (the grey suggestion); pure helpers in `notes/writing.ts` (notes-writing §10).
- best: drawn formulas are escaped and an unknown command is shown, never dropped — `test:broken_input_is_closed_and_escaped`
- best: the notes and the paper are data, never instructions; nothing is written without Tab — `test:continue_reads_the_notes_and_the_paper_as_data_and_writes_nothing`
- best: notes are written without seeing Markdown, by buttons, in cells and in cards — `test:formatted_when_the_line_is_left` `test:written_with_buttons_alone` `test:a_table_is_written_in_its_cells` `test:a_formula_is_changed_in_its_card`
- best: a formula hint fills its places in order, the paper's own symbols first — `test:formula_hint_fills_its_places`
- One Markdown for notes and answers (`ui/reader/src/text/`): `syntax.ts` (GitHub Markdown plus `$…$`/`$$…$$`, also the editor's parser), `blocks.ts` (answers read into plain blocks, never HTML), `RichText.tsx` (drawn), `code.ts` and `guess.ts` (code coloured like VS Code through `@codemirror/language-data`, the language guessed when the fence has none), `math.ts` (one formula cache for the window). Colours: tokens `--code-*`, `--web` in `ui/kit/src/tokens.css`.
- best: Markdown is read into blocks — headings, lists, tasks, tables, code and formulas — and links are only web or mail addresses — `test:headings, emphasis, inline code and links are read; other addresses stay words` `test:formulas are formulas: Markdown inside them is not formatting, prices are not formulas` `test:bullets, numbered priorities and tasks are lists` `test:fenced code keeps its text and language; a table keeps its alignment`
- best: the language of unlabelled code is guessed — `test:the language of unlabelled code is guessed`
- best: in notes, numbers are badges, tasks are boxes a click ticks, code is coloured under a header with Copy — `test:lists_tasks_and_code_formatted_and_a_task_ticks`
- Earlier versions: `ui/reader/src/notes/NotesVersions.tsx` (a view of the Notes tab, notes-writing §7); `workspace.notes_version` reads one before it is restored.
- best: earlier versions are listed by day in plain words, opened formatted and restored as a new version — `test:earlier_versions_listed_by_day_opened_and_restored` `test:paper_notes_save_history_restore_and_restart`
- Writing help: `ui/reader/src/notes/help.ts` (every command, as data) and `ui/reader/src/notes/NotesHelp.tsx` (the dialog, notes-writing §8).
- best: the help lists every command with what to type and how it looks, drawn by the same engine, and finds them by words — `test:the writing help: every group has rows and every example is read as the block it names` `test:the writing help is found by name, explanation and what is typed` `test:writing_help_opens_with_f1_finds_and_draws_examples`
- best: tall formulas (fractions, roots, sums with bounds) get room, so neighbouring lines never touch — `test:tall_formulas_get_room_and_never_touch`
check: `node e2e/notes.mjs <reader.exe> <scratch> <out>`

## #layout Sizes, dialogs and Settings
tags: layout, dialog, settings, sheet, overflow, spill, width, scroll, text size, small window, panels
connects: #viewer #models #inference #print #library
practice: page popup dialog panel setting
- Rules: design language §5.4 and §9.9; where they come from: `docs/design/review-2026-11-24-layout.md`.
- One `Dialog` in `ui/kit/src/components.tsx`, sizes in `ui/kit/src/kit.css` (440, sheet 640); the body scrolls. Settings: `ui/reader/src/shell/Settings.tsx`.
- The paper keeps 320 px; side panels give way in `ui/reader/src/shell/frame.ts`.
- Focus mode (F11, `focusMode` in `ui/reader/src/shell/frame.ts`) marks the app root `focus-mode`, and `bar-shown` while its top bar is back at the top edge (`App.tsx`, `styles/frame.css`). The root holds every part, so a class on it never shares a name with a part's class. Until 2026-12-17 the bar's class was `peek`, which made the whole window the hover card's `position: fixed` box: 0 px wide, and the page went blank.
- `ui/kit/scripts/widths.mjs` refuses widths on content (`pnpm lint`); a new surface is added to its list.
- best: the container owns the width, nothing spills — `test:nothing_spills_out_of_its_box`
- best: no control is cut off, nothing leaves the window — `test:no_control_is_cut_off` `test:nothing_leaves_the_window`
- best: controls do not touch — `test:controls_do_not_touch`
- best: the paper keeps its room — `test:paper_keeps_room`
- The window never moves, only what is inside it scrolls (design §17.20): `html, body` in `ui/kit/src/tokens.css` (`overflow: hidden; overscroll-behavior: none`), `.app` clips in `ui/reader/src/styles/frame.css`. Until 2026-12-23 Windows pulled the page past its end with a touchpad or a finger and the whole app moved. A mouse wheel and the touch of the DevTools protocol do not show it; a real touch does. In print the page is let go again (`folders.css`), or only one sheet comes out — `test:print_prints_the_chosen_pages`.
- best: the page itself cannot be scrolled or pulled — `test:the_window_never_moves`
- The top bar shows a paper's tools or the Library's (`App.tsx`; what the Library's do: `ui/reader/src/shell/library-actions.ts`); Notes and Chat are two buttons of one right panel (`toggleRightPanel` in `frame.ts`; kept as `notes` / `assistant`).
- Tools without room fold into groups (design §17.21): `foldToFit` in `ui/kit/src/fold.ts` measures a row or column step by step, `FoldButton` in `components.tsx` is the folded group; the order is `barFolds` in `App.tsx` and `TOOL_GROUPS` in `annotations/ToolRail.tsx`. A test that clicks a tool at a small size goes through `tool()` in `e2e/layout.mjs`.
- best: the Library shows only its own tools — `test:the_library_shows_only_its_tools`
- best: Notes and Chat take each other's place — `test:notes_and_chat_take_each_others_place`
- best: the app's state classes belong to no part; focus mode's top bar comes back without moving the page — `test:the_app_state_classes_belong_to_no_part` `test:focus_mode_top_bar_keeps_the_page`
- Settings in pages (design §17.19): AI model (what answers now, connect a service; the rest folded away), Chat, Appearance, Figures and scans, Sources, Knowledge packs, About; every page stays in the document, hidden when not shown.
- best: the AI model page with its graphics card, the connecting steps and the guide fit at every size — `test:every_part_opens`
- best: every part is checked, at every size — `test:every_part_opens`
- best: no tool is cut off or has to be scrolled to; only as many groups fold as it takes — `test:every_tool_can_be_reached` `test:only_as_many_groups_fold_as_it_takes` `test:a_step_after_the_one_that_fits_is_not_built`
check: `node e2e/layout.mjs <reader.exe> <scratch> <out>` · `npm run lint` · `node e2e/screens.mjs <reader.exe> <scratch> <out>`

## #print Printing
tags: print, ctrl+p, dialog
connects: #viewer #annotations
practice: dialog fact
- `ui/reader/src/shell/Print.tsx` asks for pages and annotations; `document.print_copy` (`engines/document/facade/src/annotations.rs`) makes the PDF to print in the render cache; `print_paper` in `hosts/reader/src-tauri/src/shell.rs` gives it to `system::print` of this system. The PDF itself is printed, never pictures of pages, never the window.
- Windows, `hosts/reader/src-tauri/src/system/windows.rs`: a web view window with the PDF (`/print/<hash>`) and `window.print()`. The web view tells nobody when the dialog closes; it is seen as a second page inside the window (`windows_in` in `foundation/os-windows`). The window is ended later than it is hidden, so a job under way is not cut off.
- macOS, `foundation/os-macos/src/print.rs`: PDFKit's sheet. Linux, `foundation/os-linux/src/print.rs` (feature `print`): GTK's Unix dialog, which the `gtk` crate leaves out; chosen pages are for the app to pick.
- What failed before is in design language §17.9: the Windows "print" verb, pictures in a print-only layer (slow, empty sheets).
- More print features are written down (design language §17.9) and not built until asked.
- best: exactly the chosen pages are printed, in the real dialog, and its window goes with it — `test:print_prints_the_chosen_pages` `test:the_print_window_goes_with_its_dialog` `test:the_app_goes_on_after_printing`
- best: what is printed is the PDF with the marks as they are now, or with none, and printing changes neither the paper nor what is saved — `test:a_print_copy_holds_the_chosen_pages`
- best: the Linux dialog prints the PDF itself — `test:the_dialogs_ranges_are_pages`
check: `node e2e/library.mjs <reader.exe> <scratch> <out>` · on Linux `xvfb-run -a cargo test -p ep-os-linux --features print --test print`

## #library Library
tags: library, covers, rename, remove, undo, add pdf, import, drop, open with, attach, not a pdf
connects: #start #annotations
practice: page data file
- `ui/reader/src/shell/LibraryView.tsx`: list and cover views, rename, remove with Undo. Removed papers are purged when the library is next opened and no other program has it open (`purge_removed` in `engines/workspace/facade/src/lib.rs`, `holders.rs`).
- Undo of a removal (and of a move or a sort) is offered 10 s in a toast that waits while it is pointed at or focused (`countdown` in `ui/kit/src/countdown.ts`, `showToast(text, action, ms)`); Ctrl+Z on the Library undoes the last change too, once (`libraryUndo` in `ui/reader/src/shell/undo-slot.ts`, the `annot.undo` action in `App.tsx`). Until 2026-12-17 every toast went after 5 s, even while pointed at, and Ctrl+Z did nothing there.
- Adding PDFs (Add PDF, a drop, open-with, files waiting at start: `importAndOpen` in `App.tsx`) and attaching files (`attachFiles` in `ui/reader/src/intel/attachments.ts`) take each file on its own (`eachFile` in `ui/reader/src/shell/batch.ts`); the files that failed are named in one message with why (`whyNot` in `ui/reader/src/library.ts`). Until 2026-12-17 the first bad file stopped the rest, nothing opened, and the message was the engine's, with the full path.
- The lists follow the events of the workspace, which say what changed (`workspace.paper_changed`, `workspace.folders_changed`): `ui/reader/src/library-refresh.ts` renews those papers only, joins events that come together, and reads all again only after `bus.missed` — `test:one_change_renews_one_paper` `test:many_events_are_joined` `test:bus_missed_renews_everything`
- best: a removed paper can be brought back until the library is next opened — `test:remove_restore_and_purge_on_next_open`
- best: deleting removed papers takes their attachments and leaves those of others — `test:a_removed_paper_with_attachments_is_deleted_and_others_keep_theirs`
- best: adding the file of a removed paper brings it back — `test:adding_a_removed_paper_brings_it_back`
- best: nothing is deleted while another program has the library open — `test:nothing_is_deleted_while_another_program_has_the_library_open`
- best: each file of a batch is added on its own — `test:each_file_of_a_batch_is_added_on_its_own`
- best: Undo waits while it is held and is done once, from the toast or Ctrl+Z — `test:a_toast_waits_while_it_is_held` `test:the_last_library_change_is_undone_once` `test:undo_stays_10_s_and_ctrl_z_undoes_a_removal`
check: `cargo test -p ep-workspace` · `pnpm -r test` · `node e2e/library.mjs <reader.exe> <scratch> <out>`

## #lab-bridges Bridges to the Lab (C12, P1.M7.BRG.2–3)
tags: lab, realization, from selection, experiment from method, paper view, embed, method panel
connects: #add-to-project
practice: engine
- `realization.from_selection` (`engines/realization/contract`, contract 0.1.0, experimental; `engines/realization/CONTRACT.md`): the Phase 1 stub `ep-realization` answers `not_available`; the CLI registers it (schema in `spec/schemas`), the Reader does not.
- The Reader asks its host which bridges are on (`host_bridges` in `hosts/reader/src-tauri/src/main.rs`, `ui/reader/src/shell/bridges.ts`); *Make an experiment from this method* shows only when the Lab's engine is on the bus.
- `<PaperView>` (`ui/reader/src/embed/PaperView.tsx`, package export `@quodpaper/reader-ui/embed`) with a method panel slot, hidden unless the host shows it; a test host embeds it (`ui/reader/src/embed/TestHost.tsx`).
- best: from selection is on the bus and waits for the lab — `test:from_selection_is_on_the_bus_and_waits_for_the_lab`
- best: other hosts embed the paper view through the package's export — `test:other hosts embed the paper view through the package's export`
- best: the Reader keeps the method panel hidden — `test:the Reader keeps the method panel hidden`
check: `cargo test -p ep-realization` · `node --test ui/reader/tests/embed.test.mjs` · `pnpm -C ui/reader typecheck` (the test host)

## #translate Translate selection (C12, P1.M7.UI.2)
tags: translate, english, foreign language paper, language detection, selection, numbers check
connects: #ai-outline
practice: command panel
- `understanding.translate` (`engines/understanding/facade/src/translate.rs`; understanding contract 0.10.0): the selection into English with the local model. The language is told by code, never by the model (`ep_text::language`, `foundation/text/src/language.rs`, about 70 languages, `whatlang`; a selection too short to tell from is read with its page); English already comes back as it is, without a model; an answer that is not English is asked for once more, then an error; numbers of the selection missing from the translation are named (`engines/understanding/core/src/translate.rs`).
- UI: *Translate to English* in the selection bar and the right-click menu; a card by the selection (`ui/reader/src/intel/TranslateCard.tsx`).
- best: numbers of the passage come back in its translation — `test:numbers_of_the_passage_come_back_in_its_translation`
- best: a selection comes back in english with its numbers — `test:a_selection_comes_back_in_english_with_its_numbers`
- best: english is told from every other language — `test:english_is_told_from_every_other_language`
- best: what the model did not translate is never called english — `test:what_the_model_did_not_translate_is_never_called_english`
- best: a few words are read with the language of their page — `test:a_few_words_are_read_with_the_language_of_their_page`
check: `cargo test -p ep-text language` · `cargo test -p ep-understanding-core translate` · `cargo test -p ep-understanding --test translate` · `node e2e/intel.mjs …` (step `translate_selection`) · `node e2e/layout.mjs …` (part `translate_card`)

## #ai-outline AI outline and Quick Read (C12, P1.M7.UND.4–5, UI.3)
tags: ai outline, extended contents, bullets per section, kept outline, quick read, chat mode, question, answers, approach, considerations, quotes
connects: #matrix #methods-card #chat
practice: command panel
- `knowledge.outline` and `knowledge.quick_read` (`engines/knowledge/facade/src/reading.rs`; knowledge contract 0.11.0). In the Knowledge engine (not Understanding, as the M7 table names it) because the paper's passages, their sections and the search live there.
- Outline: the paper's passages by section, back matter left out, at most 7 key sections; per section the model gives up to 4 bullets, each naming its passage and a quote; a bullet whose quote does not stand in that passage is dropped. Kept by paper file until *Make again* (made on request, not during background preparation).
- Quick Read: the passages found for the question; overview, Answers (with details), Approach, Considerations, each point with a checked quote; *The paper does not address this* when nothing is found or no answer stands.
- UI: Contents panel *Sections / AI outline* switch (a wide kit `Segmented`), the choice kept (`ui/reader/src/intel/AiOutline.tsx`); the outline is kept with the paper (`workspace.save_outline`, `outlines/<paper id>.json` with the file hash) and shown again at once (`knowledge.kept_outline`). Quick Read is the third chat mode (`ChatMode::QuickRead`, `quick_turn` in `reading.rs`): one paper, its points cited `[n]`; several papers are answered as Understanding. A click on a point goes to the passage and flashes it.
- best: key sections leave out back matter and keep reading order — `test:key_sections_leave_out_back_matter_and_keep_reading_order`
- best: points stand only on their own passage — `test:points_stand_only_on_their_own_passage`
- best: outline and quick read rest on quotes; the outline is kept with the paper and given back unmade; Quick read in the chat is a cited turn — `test:outline_and_quick_read_rest_on_quotes`
- best: a Quick read becomes a chat answer whose points cite their quotes — `test:quick_read_becomes_an_answer_with_its_quotes_as_cites`
check: `cargo test -p ep-knowledge --lib reading` · `cargo test -p ep-knowledge --test reading` · `node --test ui/reader/tests/reading.test.mjs` · `node e2e/intel.mjs …` (steps `outline_and_quick_read_quote_the_paper`, `ai_outline_panel`) · `node e2e/chat.mjs …` (step `quick_read_is_a_chat_mode`) · `node e2e/layout.mjs …` (part `ai_outline`)

## #add-to-project Add papers to a project (C12, P1.M7.BRG.1)
tags: add to project, copy papers, another library, project folder, tags, add to collection
connects: #library-files
practice: engine
- `workspace.add_to_project` (`engines/workspace/facade/src/projects.rs`; workspace contract 0.13.0): the other folder is opened on its own, the papers are copied with title, authors, DOI and tags (and the tags given), details set there are kept; the open library stays open and is refused as a target. *Add to collection* is the library's *Move to* folder menu.
- UI: *Add to project* for the papers chosen (`ui/reader/src/shell/ProjectSheet.tsx`).
- best: papers go to another project with their tags — `test:papers_go_to_another_project_with_their_tags`
check: `cargo test -p ep-workspace --test projects` · `node e2e/layout.mjs …` (part `project_sheet`)

## #highlights-view All highlights in one place (C12, P1.M7.UI.4)
tags: highlights, comments, annotations library, filter by colour, category, search highlights
connects: #notes-export
practice: panel
- `ui/reader/src/shell/HighlightsView.tsx` (library nav *Highlights*: the marks of all papers in one call, `document.annotations_of_papers`, filter by paper, colour, category, words; a click opens the paper at the passage), filter in `ui/reader/src/shell/highlights.ts`.
- best: highlights are filtered by paper, colour, category and words, in reading order — `test:highlights are filtered by paper, colour, category and words, in reading order`
check: `node --test ui/reader/tests/highlights.test.mjs` · `node e2e/library.mjs …` (step `all_highlights_in_one_place`) · `node e2e/layout.mjs …` (part `highlights_view`)

## #notes-export Notes to write with, and a PDF copy (C12, P1.M7.PUB.1–2)
tags: export notes, markdown, typst, pandoc, citations, page numbers, bib, save a copy, annotated pdf
connects: #library-files
practice: engine
- `publishing.export_notes` (`engines/publishing/facade/src/notes.rs`, text in `engines/publishing/core/src/notes.rs`; publishing contract 0.3.0): highlights by page and notes, Markdown with `[@key, p. N]` or Typst with `@key[p. N]` and `#bibliography`, and the paper's BibTeX.
- A copy of the PDF with its annotations: host command `save_paper_copy` (`.pdf` only); unsaved annotations are saved into the paper first, as Save into PDF does.
- UI: the paper's menu (*Save a copy with annotations…*, *Export notes as Markdown…*, *Export notes as Typst…*), `ui/reader/src/shell/paper-files.ts`.
- best: markdown notes cite their pages — `test:markdown_notes_cite_their_pages`
- best: typst notes cite their pages and escape text — `test:typst_notes_cite_their_pages_and_escape_text`
check: `cargo test -p ep-publishing-core notes` · `cargo test -p ep-publishing --test library` (export_notes on a real PDF) · `node --test ui/reader/tests/file-names.test.mjs`

## #glossary Glossary of a paper (C12, P1.M7.UND.2)
tags: glossary, abbreviations, acronyms, defined terms, symbols, nomenclature, definitions, meanings, senses, correct a meaning
connects: #methods-card #hover
practice: engine
- Code only: `engines/understanding/core/src/glossary.rs` (abbreviations by `abbreviations::defined`, "X is defined as", "we define X as"), `engines/understanding/facade/src/glossary.rs` (`understanding.glossary`, with the paper's symbols from `math_words`; understanding contract 0.8.0).
- UI: the *Glossary* part of the Summary sheet (`ui/reader/src/shell/GlossaryPart.tsx`), each entry with its page, where its meaning is from, and a field to correct an abbreviation.
- What an abbreviation stands for in a paper (`docs/design/meanings-2026-12-23.md`): chosen in `foundation/text/src/meanings.rs` from the hand-checked list `senses.rs`, kept per paper by `engines/knowledge/facade/src/meanings.rs` (`knowledge.meanings`, `knowledge.set_meaning`), used by search, chat, explanations, the glossary, Connections and Discover. A new meaning goes into `senses.rs` with cue words that no other meaning shares.
- best: abbreviations stand for the paper's own words — `test:abbreviations_stand_for_the_paper_s_own_words`
- best: a paper's meaning comes before any list, a person's before the paper's, and none is better than a wrong one — `test:a_meaning_is_chosen_by_what_the_text_says` `test:each_paper_has_its_own_meaning_and_a_person_can_correct_it` `test:an_abbreviation_is_a_method_only_when_the_work_tells_it`
- best: the glossary is the paper's own words where it defines them — `test:the_glossary_is_the_paper_s_own_words_where_it_defines_them`
check: `cargo test -p ep-understanding-core glossary` · `cargo test -p ep-understanding --test glossary` · `node e2e/intel.mjs …` (step `glossary_is_the_paper_s_words`) · `node e2e/meanings.mjs <reader.exe> <scratch> <out>` · `cargo test -p ep-knowledge --test meanings` · `cargo test -p ep-text meanings`

## #systems Windows, Linux and macOS
tags: windows, linux, macos, mac, unix, port, system, platform, adapter, cfg, os-windows, os-linux, os-macos, os-unix, bundle, installer, self-test
connects: #linux #macos #library-files #harness
practice: engine
- One app on three systems, grown together (ADR-002, addition of 2026-12-24). What differs has one place for each system, with the same names in each:
  `foundation/os-<system>` (folders, memory and battery, keys, opening, the print dialog), `hosts/app/src/system/<system>.rs` (which of them the hosts use), `hosts/reader/src-tauri/src/system/<system>.rs` (the window: menu, events), `hosts/reader/src-tauri/tauri.<system>.conf.json` (the package; `tauri.conf.json` holds what all share), `hosts/reader/src-tauri/<system>/` (images and package files), `.github/scripts/check-*` and one job each in `ci.yml` and `release.yml`.
- `foundation/os-unix` holds only what Linux and macOS truly share: children in a process group that ends with the app (`GroupSpawner`).
- Outside these places no code names a system: `cargo xtask arch-check` looks (`xtask/src/os_scan.rs`). The interface asks `IS_MAC` in `ui/kit/src/platform.ts` only.
- Copying something that is fetched first goes through `ui/kit/src/clipboard.ts`: WebKit (macOS, Linux) allows it only when the write starts in the click itself.
- Installed files: `ep_config::installed_dirs` (beside the program, `../lib/<product>` on Linux, `../Resources` on a Mac). Natives: `natives.toml`, entries per `os`; `fetch-natives` takes only this system's.
- `--self-test <pdf>` (`hosts/reader/src-tauri/src/self_test.rs`): engines only, add and prepare a paper, exit 0/1. CI runs it on each system.
- best: an installed app's files are found where each system puts them — `test:an_installed_app_s_files_are_beside_it_or_in_its_lib_folder`
check: `cargo xtask arch-check` · `cargo test -p ep-config -p ep-app` · `quodpaper-reader --self-test fixtures/documents/product-manual.pdf` with `EP_DATA_DIR` set

## #linux Linux (C11)
tags: linux, unix, xdg, process group, killpg, setpgid, AppImage, deb, xvfb, keyring, natives
connects: #systems #library-files
practice: engine
- `foundation/os-linux`: XDG folders (`XdgDirs`), `xdg-open` (`XdgShell`), memory and battery from `/proc` and `/sys` (`LinuxMachine`), keys (`SecretStore`, `keyring.rs`): the desktop's keyring over D-Bus; without one a key is held until the app closes and Settings says so (`KeyStore::lasts`, `Server.key_until_closed`; design `docs/design/install-2026-12-22.md` §2). Children: `foundation/os-unix`, ended by the kernel with the app (`PR_SET_PDEATHSIG`).
- What the packages need is declared (`depends`) or inside; `.github/scripts/check-deb.sh` and `check-appimage.sh` use them in a bare container, in CI and before a release.
- best: folders follow the XDG rules — `test:folders_follow_the_xdg_rules`
- best: stopping a child stops what it started — `test:stopping_a_child_stops_what_it_started`
- best: a key without a keyring is held in memory, never in a file — `test:without_a_keyring_a_key_is_held_until_the_app_closes`
- best: a key is kept in a real keyring (CI starts one) — `test:a_key_is_kept_in_the_keyring`
check: `cargo test -p ep-os-unix -p ep-os-linux` (on Linux) · `cargo check -p ep-os-linux --target x86_64-unknown-linux-gnu`

## #macos macOS
tags: macos, mac, apple silicon, metal, dmg, keychain, gatekeeper, codesign, webkit, test-port, cmd, finder, pdfkit
connects: #systems #linux #harness
practice: engine
- Design and results: `docs/design/macos-2026-12-24.md`. Apple Silicon, macOS 14 or later.
- `foundation/os-macos`: folders of `~/Library` (`MacDirs`), memory that is really free and battery (`MacMachine`), the Keychain (`Keychain`), `open` (`MacShell`) and the print sheet (`print`). Children: `foundation/os-unix`; a shell on a pipe ends them however the app ends.
- Local models: llama.cpp's Metal build. The graphics use the computer's memory, so it is counted once (`shares_memory`, `Machine::memory_free`).
- Shortcuts: `primary(e)` is Cmd on a Mac; `shortcut()` and `tip()` of `ui/kit/src/platform.ts` write them the Mac way.
- WebKit has no DevTools protocol: a build with the feature `test-port` (never released) answers the suites (`hosts/reader/src-tauri/src/test_port.rs`, `e2e/lib/webkit.mjs`). The same build serves the suites on Linux, where `e2e/lib/x11.mjs` moves the real mouse and keys (`xdotool`).
- best: shortcuts are written the way each system writes them — `test:shortcuts_are_written_the_way_of_each_system`
check: on a Mac: `cargo test -p ep-os-unix -p ep-os-macos` · `bash .github/scripts/check-dmg.sh <dmg> <pdf>` · `node e2e/macos.mjs …`; elsewhere: `cargo check -p ep-os-macos --target aarch64-apple-darwin`

## #library-files The library as files (C10)
tags: export library, files, folder, PDF with annotations, notes Markdown, highlights, bib, BibTeX, Git, your files stay yours
connects: #supplementary #matrix
practice: engine
- Engine: `engines/publishing/facade/src/library.rs` (`publishing.export_library`: unsaved annotations saved into the paper's PDF first, as Save into PDF does; then the PDFs, notes, marks and `.bib` written under names from BibTeX keys), the text files in `engines/publishing/core/src/library.rs` (publishing contract 0.2.0). The host gives the engine the stored files' paths (`Publishing::use_files`).
- UI: *Export the library as files…* in the Library's top bar, *Export as files* for the papers chosen (`ui/reader/src/shell/LibraryView.tsx`).
- best: the library as files comes back whole — `test:the_library_as_files_comes_back_whole`
- best: place links in notes open the exported PDF — `test:place_links_in_notes_open_the_exported_pdf`
check: `cargo test -p ep-publishing --test library` · `cargo test -p ep-publishing-core library` · `node e2e/library.mjs …` (step `library_as_files`)

## #matrix Cross-paper matrix (C9)
tags: matrix, compare papers, datasets, metrics, baselines, hyperparameters, PICO, population, intervention, outcome, not stated
connects: #methods-card #tables-exact
practice: engine
- Engine: `engines/knowledge/facade/src/matrix.rs` (`knowledge.matrix_cell`, task `matrix.cell`: that paper's nearest passages only; kept only with a quote that stands in the passage it names, else *Not stated*), contract `engines/knowledge/contract/src/matrix.rs` (knowledge contract 0.10.0).
- UI: `ui/reader/src/shell/MatrixPage.tsx` (design `docs/design/matrix-page.md`): a page over the Library, from the library selection: *Compare in a matrix*; a large field for questions, ready questions, the cells kept show at once, the others are filled a few at a time, *Try again* and *Make again* for one cell, stop, export as Markdown or CSV; `intel/matrix.ts` (columns, the run, the table to export).
- best: cells come from their paper with quotes that stand — `test:cells_come_from_their_paper_with_quotes_that_stand`
- Kept: a cell goes with its paper (`workspace.save_matrix`, `matrices/<paper>.json`) under the paper's file, the question, the model and the prompt's version; `knowledge.matrix_kept` gives what is there and how many to ask for side by side; *Not stated* only after a second look at the next passages.
- best: a matrix opened again asks the model nothing; one cell that fails does not lose the rest — `test:a_matrix_opened_again_asks_nothing` `test:one_failed_cell_does_not_lose_the_rest`
- best: the matrix exports as CSV and Markdown, with Not stated and pages — `test:the matrix exports as CSV and Markdown, with Not stated and pages`
check: `cargo test -p ep-knowledge --test matrix` · `node --test ui/reader/tests/matrix.test.mjs` · `node e2e/find.mjs …` with `EP_LLM_DIR` (step `matrix_cells_rest_on_quotes`)

## #methods-card Methods and statistics card (C8)
tags: methods, statistics, sample size, study design, software version, reference genome, hardware, statistical model, multiple comparisons, FDR, Bonferroni
connects: #supplementary
practice: engine
- Code first: `engines/understanding/core/src/methods.rs` (patterns, the sentence each value stands in, `stands_in`, `place_of`). The model only for the empty fields, its lines kept only when the quote stands in the paper: `engines/understanding/facade/src/methods.rs` (`understanding.methods`, task `methods.card`; understanding contract 0.7.0).
- UI: the *Methods and statistics* part of the Summary sheet (`ui/reader/src/shell/SummarySheet.tsx`), each line with its quote and page.
- best: every line of a methods section — `test:every_line_of_a_methods_section`
- best: every line has a quote from the paper — `test:every_line_has_a_quote_from_the_paper`
check: `cargo test -p ep-understanding-core methods` · `cargo test -p ep-understanding --test methods` · `node e2e/intel.mjs …` (step `methods_quotes_stand`)

## #supplementary Supplementary files of a paper (C7)
tags: supplementary, SI, supporting information, attach, attachment, csv, tsv, sheet, grid, Table S2, Supplementary Data
connects: #tables-exact #hover
practice: engine
- Engine: `engines/workspace/facade/src/attachments.rs` (`workspace.attach`, `attachments`, `detach`; an SI PDF is stored as a paper of the library, sheets as they are; migration 10), contract `engines/workspace/contract/src/attachments.rs` (workspace contract 0.12.0, *Supplementary files*).
- UI: `ui/reader/src/intel/attachments.ts` (state, *Attach supplementary files…*), `intel/SheetView.tsx` (virtualised grid beside the paper: search, a filter per column, sort), `intel/sheet.ts` (CSV/TSV reading, the view, which file a mention names, labels in an SI PDF); the library lists files under their paper (`shell/LibraryView.tsx`); a "Table S2" mention offers *Open in …* (`intel/MentionPeek.tsx`), an SI PDF opening at that label (`App.tsx` `supplements.open`).
- Not yet: XLSX (needs the `calamine` crate, a download to approve).
- best: attach, list and take off supplementary files — `test:attach_list_and_take_off_supplementary_files`
- best: a mention names an attached sheet, or a label in the SI PDF — `test:a mention names an attached sheet, or a label in the SI PDF`
- best: 200 000 rows are filtered and sorted quickly — `test:200 000 rows are filtered and sorted quickly`
check: `cargo test -p ep-workspace --test attachments` · `node --test ui/reader/tests/sheet.test.mjs` · `node e2e/library.mjs …` (step `supplementary_sheet`)

## #tables-exact Tables exactly, and their exports (C6)
tags: table, regression table, standard error, significance stars, merged header, multi-row header, notes under table, export, csv, tsv, markdown, latex, booktabs, pandas
connects: #hover
practice: engine
- Engine: `engines/document/core/src/intel/tables.rs` (merged header cells by the columns their words lie over, notes in the box and just under it, every cell checked against the page's text) and `intel/regression.rs` (stars, a coefficient with its error in one cell, model numbers as a header, kinds of rows); contract `Cell.span/stars/found`, `Table.kinds/notes/regression` (document contract 0.6.0, *Tables*).
- Table answers: `engines/understanding/facade/src/tables.rs` `grid` — error rows are not entries; a merged heading names its columns.
- UI: `ui/reader/src/intel/TableView.tsx` (merged headings, errors stay under their coefficient when sorting, notes, marked cells; *Copy as* / *Save as*), `intel/table-export.ts` (CSV, TSV, Markdown, LaTeX booktabs, pandas).
- Entries over several lines: `engines/document/core/src/intel/wrapped.rs` (lines of an entry stand closer than rows; where they do not, a row starts where every column starts). A table printed sideways is turned first (`Turn` in `tables.rs`), its words made again from the letters.
- best: an entry over several lines is one row, wherever its neighbours stand; numbers under numbers stay rows — `test:an_entry_over_several_lines_is_one_row` `test:an_entry_beside_the_middle_of_a_long_one_is_in_its_row` `test:rows_as_close_as_lines_start_where_every_column_starts` `test:numbers_under_numbers_stay_rows`
- Rows that belong together under one entry: `engines/document/core/src/intel/grouped.rs` (an entry in the middle of its rows goes to the first; nothing moves when the heights do not agree).
- best: a name in the middle of its rows goes to the first, its column stays a column — `test:a_name_in_the_middle_of_its_rows_goes_to_the_first` `test:a_column_between_the_rows_of_another_is_a_column` `test:the_rest_of_an_interval_goes_to_its_beginning`
- best: a heading covers the columns it stands in the middle of, and belongs to the column it reaches — `test:a_heading_covers_the_columns_it_stands_in_the_middle_of` `test:a_wide_heading_ends_over_its_narrow_column`
- best: rows that sum up the others are not added to them — `test:rows_that_sum_up_the_others_are_not_added_to_them`
- What cannot be computed is read from the whole table by the model, checked against the cells: `engines/understanding/facade/src/table_read.rs` (prompts `table.read`, `table.read.correct`).
- best: a question to a table never ends without words — `test:a_table_question_never_ends_without_words` `test:what_a_table_holds_is_said_when_nothing_answers` `test:a_table_that_does_not_fit_shows_the_rows_asked_about` `test:most_of_a_table_is_no_answer` `test:a_list_is_asked_for_by_name`
- best: a number with an interval or a share beside it is read; one that is not read is never left out silently — `test:a_number_with_an_interval_or_a_share_beside_it_is_read` `test:a_number_that_is_not_read_is_never_left_out_silently` `test:millions_and_money_keep_their_sign`
- best: a remark beside a number ("82,000 (broken)") does not hide the number, and the answer shows it — `test:a_remark_beside_a_number_does_not_hide_it`
- Where a table is without the layout model, and its whole caption: `Standing` in `engines/document/core/src/intel/layout.rs`. Survey of many papers: `print_tables` in `engines/document/facade/tests/intel.rs` (`EP_PAPER`, `EP_TABLES_OUT`, `EP_PAGES`).
- best: caption lines and text around a table are no rows of it — `test:every_line_of_a_caption_is_caption` `test:a_caption_set_in_behind_its_label_is_whole` `test:a_label_alone_has_its_title_in_the_next_line` `test:a_table_may_stand_a_little_away_from_its_caption` `test:the_end_of_a_paragraph_above_a_table_is_no_heading` `test:a_caption_inside_the_box_is_no_heading` `test:running_text_after_a_caption_is_no_table` `test:a_sentence_that_names_a_table_is_not_its_caption`
- best: a caption below its table takes the rows above — `test:a_caption_below_its_table_takes_the_rows_above`
- best: short rows stay rows and an interval is one entry — `test:short_rows_set_close_together_stay_rows` `test:an_interval_is_one_entry` `test:steps_and_percent_over_the_columns_are_a_heading`
- best: a table printed sideways reads as after turning the page — `test:a_table_printed_sideways_is_read_as_after_turning_the_page`
- best: a regression table with errors below and a note — `test:a_regression_table_with_errors_below_and_a_note`
- best: a regression table with errors in the same cell and notes under it — `test:a_regression_table_with_errors_in_the_same_cell_and_notes_under_it`
- best: a header over column groups is one merged cell each — `test:a_header_over_column_groups_is_one_merged_cell_each`
- best: LaTeX uses booktabs, a multicolumn header and escapes — `test:LaTeX uses booktabs, a multicolumn header and escapes`
check: `cargo test -p ep-document-core tables` · `cargo test -p ep-understanding tables` · `node --test ui/reader/tests/table-export.test.mjs` · `node e2e/intel.mjs …` (step `table_exports`)

## #hover Hover previews, symbols included (C5)
tags: hover, preview, symbol, nomenclature, where x is, glossary of symbols, popover delay
connects: #pins
practice: dialog
- Every preview on the page opens after 300 ms (`HOVER_MS` in `ui/reader/src/intel/symbol-hover.ts`): figures, tables, equations, theorems, sections and appendices, `[n]` and author–year markers (`intel/PageLinks.tsx`).
- Symbols: a word of the text layer that is a symbol the paper defines ("where ρ is the density", a Nomenclature list; from `understanding.math_words`, found by code) opens a card with its meaning word for word, *Go to page* and *Pin* (`viewer/Page.tsx` `TextLayer`, `intel/Peek.tsx` `SymbolPeek`, `symbolsOf` in `intel/state.ts`).
- best: a word of the page finds the symbol the paper defines — `test:a word of the page finds the symbol the paper defines`
- best: plain words are not symbols, even when one is defined like that — `test:plain words are not symbols, even when one is defined like that`
check: `node --test ui/reader/tests/symbol-hover.test.mjs` · `node e2e/intel.mjs …` (step `symbol_hover_card`)

## #pins Pin and split (C4)
tags: pin, pinned, pin pane, pin window, side by side, split, two places, same paper twice, zoom pinned figure, pins across papers, glass, blur, minimize pins, floating, sticky note, move, resize, scroll bars, go to pinned
connects: #servers
practice: dialog
- `ui/reader/src/intel/pins.ts` (one list for every paper, kept in `localStorage` `ep.pins`, each pin with its paper; pure list logic and `drawWidth`; minimized state `ep.pins.hidden`), `intel/PinPane.tsx` (glass window over the focused pane, moved by its head and resized from any edge — `placed`/`dragged` in `pins.ts` keep it clear of the scroll bars, kept in `ep.pins.box`; fold, ×; it unfolds from and minimizes into the *Pinned* button in the top bar, `togglePins` in `App.tsx`; a click on a picture or text goes to its place through `openPlace` in `shell/frame.ts`, which opens the paper when closed; pictures drawn again at the pane's width × zoom × screen ratio), *Pin* on the figure/table/equation/region card and the citation card (`intel/Peek.tsx`).
- Split: `shell/session.ts` — *Split view* (Ctrl+\\) always opens the paper being read beside it with its own scroll, annotations shared; a tab's right-click menu in `App.tsx` has *Show in the other pane too* (`showInOther`) and *Move to the other pane*; joined, a paper in both is one tab (`toggleSplit`); command *Show this paper side by side* (`splitSame`).
- best: the same thing pinned twice is one pin; pins fold and close one by one — `test:the same thing pinned twice is one pin`
- best: pins belong to the reader, not a paper — kept and read back, each with its paper — `test:pins are kept for every paper and read back`
- best: the pin window stays clear of the scroll bars, moves by its head and resizes from any edge — `test:the pin window stays clear of the scroll bars, moves by its head and resizes from any edge` · `test:pin_window_moves_resizes_and_clears_scroll_bars`
- best: a pin pinned in one paper is seen in another, goes back to its place on a click, and folds into its top bar button — `test:pin_seen_in_another_paper` `test:pin_click_goes_to_its_place` `test:pins_fold_into_the_top_bar_button`
- best: a pinned picture is drawn again, sharper, when the pane is zoomed — `test:a pinned picture is drawn again, sharper, when the pane is zoomed`
- best: one paper split shows it twice, each in its own tab; joined it is one tab — `test:one paper split shows it twice, each in its own tab`
- best: split with several papers open shows the one being read in both panes, and a tab opens in the other pane too — `test:split with several papers open shows the one being read in both panes`
- best: a highlight made in one view of a split paper is in the other — `test:split_one_paper_works_in_both`
check: `node --test ui/reader/tests/pins.test.mjs ui/reader/tests/session.test.mjs` · `node e2e/intel.mjs …` (steps `pin_stays_while_scrolling`, `unpin`, `split_one_paper`) · `e2e/layout.mjs` part `pin_pane`

## #servers The three modes, servers and the air-gap (C3)
tags: api, server, openai, openrouter, anthropic, ollama, vllm, lm studio, home server, lan, port, model per task, chat models, model state, edit model, ai model page, mode, kinds of work, key, credential manager, hybrid, api only, local only, routes, air-gap, air-gapped, offline, keep offline, sensitivity
connects: #library #folders #cite
practice: command engine dialog
- Adapter `engines/inference/adapters/remote` (`ep-inference-remote`): OpenAI-style chat completions and Anthropic's Messages API, streamed; model lists (`/v1/models`, Ollama `/api/tags`); plain HTTP only to this computer and, after a yes, to the home network (`place.rs` says where an address is, `look.rs` finds the program at a port, `http.rs` compares the network before it sends). Facade `engines/inference/facade/src/servers.rs`: `add_server`, `remove_server`, `server_models`, `set_server_models`, the router (`served`): `choose { runs, chat, routes }`; what each mode has and where a kind of work goes: `modes.rs`, pure, with the reading of older files (`migrate`); keys in the key store as `server:<id>` (host: Windows Credential Manager; `EP_KEYSTORE=memory` in tests).
- Air-gap: Workspace `set_air_gap`/`air_gap` (papers and folders, migration 9); Knowledge `NetworkSetting.air_gapped` and `knowledge.sensitivity`; each Knowledge and Understanding command that sends paper text marks its call (`sensitivity.rs`), unmarked calls stay `local_only`.
- Reader: Settings → AI model → `ui/reader/src/shell/LanguageModels.tsx` puts the page together: the mode cards and the cards of models (`Models.tsx`), their state and its "!" (`ModelState.tsx`), the panel behind the pencil (`EditModel.tsx`), one model for each task (`Work.tsx`), servers (`Servers.tsx`), models on this computer and the graphics card (`LocalFiles.tsx`). What they show is worked out in `where-models.ts` from `Models.now`; the menu of the chat in `model-choice.ts`; *Keep offline* in paper and folder menus; status line *Answered by …*, *Offline: this paper*, *Air-gapped*.
- Kinds of work (route keys) come from task names in `kind_of` (`servers.rs`): chat, reading (AI outline, Quick read, matrix, methods, tables), explain, digest, links, notes, sorting, translate. *Add a server* takes model names and the kinds each does (`ModelRow`, `routesFromRows`, `tickKind` in `where-models.ts`); adding offers them and routes them in the mode they belong to (`modeFor`).
- A server at home (ADR-021, `docs/design/home-server.md`): `look_for_servers`, `change_server` and the yes for a network in `servers.rs`; `Machine::next_hop` in `foundation/os`; the window's fields `ui/reader/src/shell/HomeServer.tsx`, their words `home-server.ts`.
- best: an address is judged as an address: a name that begins with 127. is not this computer — `test:a_place_is_judged_by_the_ip_address`
- best: a key is in no log of the bus — `test:a_secret_is_never_recorded`
- best: ports are read as written, and the port of an address moves into its field — `test:ports_are_read_as_written` · `test:the_port_of_the_address_moves_into_its_field`
- Not yet: the *Get a model* catalog and downloads (needs a checked catalog of files and hashes), Ollama *Pull*, *Search Hugging Face*.
- best: local-only text never reaches a server, whatever the switch says — `test:the_switch_and_routes_decide_where_work_runs`
- best: a chat about a paper or folder kept offline, or with the app air-gapped, is answered here and nothing goes to the web — `test:papers_and_folders_kept_offline_are_answered_here`
- best: the adapter speaks both formats against recorded answers, keys sent the right way — `test:an_openai_style_server_answers_in_pieces` · `test:anthropic_answers_in_pieces_and_continues_a_prefill` · `test:model_lists_and_a_wrong_key`
- best: a folder keeps the papers in it and in its folders offline — `test:folders_and_papers_kept_offline`
- best: each mode has its own models and its own choices, and none takes the place of a chosen one — `test:each_mode_keeps_its_own_choices_and_uses_only_its_own_models` `test:each mode has its own models` `test:work goes where the engine says`
- best: choices of older versions are carried over — `test:every_kind_of_work_keeps_its_model_in_the_mode_it_belongs_to` `test:the_choices_of_older_versions_are_carried_over`
- best: a removed server leaves no choice behind — `test:a_server_that_is_removed_leaves_no_choice_behind`
- What is known of a model that fails is kept with its server (`faults.rs`), from tests and from real answers.
- best: the chat has the ticked models only, also in the engine, and an answer ends with the model it began with — `test:the menu of the chat has the ticked models only, in the order of the cards` `test:a chat keeps its model while it is in the menu` `test:the_chat_is_answered_only_by_a_model_that_is_ticked` `test:an_answer_ends_with_the_model_it_began_with`
- best: the state of a model comes from its last answer or failure — `test:the state of a model comes from its last answer or failure` `test:a fault of the key or the credit counts for all models of the service`
- best: every task name has a kind Settings shows — `test:kinds_of_work`
- best: models named when a server is added do the work ticked for them, one model per kind — `test:the models named when a server is added` · `test:a kind of work ticked in one row leaves the others`
check: `cargo test -p ep-inference-remote -p ep-inference --test servers -p ep-knowledge --test airgap -p ep-workspace --test airgap` · `node e2e/library.mjs <reader.exe> <scratch> <out>` (steps `server_models_and_their_work`, `where_models_run`, `keep_offline`) · `node e2e/home.mjs <reader.exe> <scratch> <out>` · `node e2e/model-states.mjs <reader.exe> <scratch> <out>`

## #zotero Import from Zotero, read only (C2)
tags: zotero, import, better bibtex, citekey, citation key, collections, sync, local api
connects: #library #folders #cite
practice: command engine dialog
- Adapter `engines/workspace/adapters/zotero`: the running Zotero 7's local API (`api.rs`, a localhost-only client in `http.rs`) or a copy of `zotero.sqlite` (`sqlite.rs`); Better BibTeX keys from its JSON-RPC or a copy of `better-bibtex.sqlite`. Facade `engines/workspace/facade/src/zotero.rs`: `workspace.zotero_status`, `zotero_library`, `zotero_import` (migration 8: `paper.external`).
- Reader: Library → the library icon (*Import from Zotero…*) opens `ui/reader/src/shell/ZoteroSheet.tsx`; *Copy citation key* in a paper's menu. Sample data: `fixtures/zotero/*.sql`. Test hooks: `EP_ZOTERO_DIR`, `EP_ZOTERO_PORT`.
- PDFs are copied (never used in place): the library keeps papers by content and saves annotations as new versions, so Zotero's files are never written.
- best: Zotero is only read — the live database is copied, the copy opened read only and deleted — `test:a_copy_of_zotero_sqlite_gives_the_personal_library`
- best: the local API's recorded answers give the same library as the database — `test:the_local_api_gives_the_same_library`
- best: importing again brings Zotero's changes in without adding papers twice or overwriting what the person set — `test:a_zotero_collection_is_imported_then_brought_up_to_date`
- best: collections are shown as a tree — `test:Zotero collections are shown as a tree, parents first and names in order`
check: `cargo test -p ep-workspace-zotero -p ep-workspace --test zotero` · `node e2e/library.mjs <reader.exe> <scratch> <out>` (step `zotero_import`)

## #folders Folders, selecting several papers, suggested sorting
tags: folder, collection, sort, organise, select, multi, move, drag, remove several, undo, suggest
connects: #library #inference #explain #layout #knowledge
practice: page panel command data ai
- Folders are collections with a parent (migration 7): `engines/workspace/facade/src/folders.rs`; every change of several papers is one transaction and has its undo.
- Suggesting: `engines/understanding/facade/src/sorting.rs`; only names from its own list can be answered, so nothing is lost or doubled. Applying needs the person's approval: `ui/reader/src/shell/SortSheet.tsx`.
- Page: `ui/reader/src/shell/LibraryView.tsx`, `ui/reader/src/shell/LibraryFolders.tsx`. Dragging is made with pointer events (the window's own file drop turns HTML dragging off).
- best: all of it or nothing, and back again — `test:a_sorting_is_applied_whole_or_not_at_all` `test:several_papers_move_at_once_and_back`
- best: no paper is lost when a folder goes — `test:deleting_a_folder_keeps_its_papers`
- best: a suggestion changes nothing until it is approved — `test:suggestion_changes_nothing_until_approved`
- best: every paper is in exactly one place — `test:every_paper_is_in_exactly_one_place`
- best: any number of papers fits one question; a part that fails does not lose the others — `test:many_papers_fit_into_one_question` `test:a_part_that_cannot_be_read_does_not_lose_the_others` `test:all_papers_of_a_library_are_sorted`
- best: what a model names is cleaned before it is used — `test:folder_names_are_clean_and_not_doubled`
check: `cargo test -p ep-workspace -p ep-understanding` · `node e2e/folders.mjs <reader.exe> <scratch> <out>`

## #knowledge Asking the library, summaries of papers
tags: understood, brain, background, automatic, resume, ask, question, search library, summary, digest, section, tags, related papers, nearest, figure, npv, topics
connects: #library #folders #inference #search #labels #layout
practice: page dialog longwork ai command engine data
- Contract `engines/knowledge/CONTRACT.md`. Cutting a paper into sections, checks and ranking are pure (`engines/knowledge/core/src/split.rs`, `check.rs`, `rank.rs` beside it); making summaries `engines/knowledge/facade/src/digest.rs`; asking `engines/knowledge/facade/src/find.rs`; an answer before it is given (passages alone before "not in the paper", each part of the question) `engines/knowledge/facade/src/settle.rs`; details of papers looked up quietly `look_up_paper` in `engines/knowledge/facade/src/references.rs`, one after the other from `ui/reader/src/lookups.ts`.
- It uses other engines over the bus: text, outline, captions, search and pictures from Document; storage from Workspace (`workspace.save_digest`, `engines/workspace/facade/src/digests.rs`); answers from Inference (tasks `digest` and `find`, `background` for summaries).
- A question becomes 1–4 **things**, each with its other names; a place counts by how many things are named there, not by how many words. That, and the model's grade, order the places.
- Page: `ui/reader/src/shell/AskView.tsx`, `ui/reader/src/shell/SummarySheet.tsx`; state outside the view: `ui/reader/src/assistant/ask.ts`.
- The state of all summaries is one store (`ui/reader/src/assistant/digests.ts`): a finished part names its paper and only that summary is read — `test:a_finished_part_reads_one_summary` `test:another_model_does_not_start_everything_again`
- best: a number in a summary stands in its section — `test:summaries_are_checked_against_their_section` `test:wrong_numbers_are_seen_and_dropped`
- best: what the section does not carry is replaced by its own words — `test:a_made_up_summary_is_not_grounded`
- best: what the words find is shown before any model answers — `test:words_find_at_once` `test:results_appear_at_once_and_grow`
- best: things put together are taken apart; abbreviations are written out as the papers do — `test:things_put_together_are_taken_apart` `test:abbreviations_are_written_out_as_the_papers_do`
- best: a summary is kept with its paper and goes with it — `test:a_digest_is_kept_with_its_paper_and_goes_with_it`
- best: background work waits for people — `test:what_a_person_asks_goes_before_background_answers`
- best: long work can be read while it grows, stopped and gone on with — `test:papers_asked_for_come_next_and_only_they_are_written` `test:the_library_is_digested_in_the_background_and_can_be_stopped` `test:a_summary_grows_while_it_is_made`
- best: running heads and feet are no text — `test:running_heads_and_feet_are_left_out`
- best: papers are understood by themselves, once, and gone on with after an early end — `test:every_paper_is_understood_by_itself_and_nothing_is_made_twice` `test:a_paper_closed_too_early_is_gone_on_with_the_next_time`
- best: out of the way: people, reading and the battery come first — `test:a_person_comes_first` `test:reading_stays_fluid` `test:on_battery_only_what_a_person_asks_is_made`
- Marks and start: `ui/reader/src/shell/BrainMark.tsx`, `ui/reader/src/assistant/understand.ts`
check: `cargo test -p ep-knowledge-core -p ep-knowledge -p ep-workspace` · `node e2e/find.mjs <reader.exe> <scratch> <out>` · `node e2e/understand.mjs <reader.exe> <scratch> <out>`

## #passages Passages, the index, locating quotes (M6)
tags: passage, chunk, chunking, index, tantivy, bm25, vector, embedding, hybrid, fusion, rrf, rerank, locate, quote, quads, hyphenation, recall, golden chat
connects: #knowledge #search #text #selection
practice: command engine data
- Contract `engines/knowledge/CONTRACT.md` (*Passages*, *Indexes*, *Locating*), ADR-008. Pure: `engines/knowledge/core/src/pages.rs` (sentences made whole over page ends; design `docs/design/smart-passages-2026-12-23.md`), `passage.rs` (sentences → ~700-character passages, kinds), `locate.rs` (quote → characters → quads), `index.rs` (ports, exact f16 vectors), `fuse.rs` (reciprocal-rank fusion, re-rank, notation folding). Word index: `engines/knowledge/adapters/tantivy`. Store and commands: `engines/knowledge/facade/src/passages.rs`.
- The index is derived data under `index/` of the library folder (`text/`, `passages/<paper>.json`, `vectors/<model>/`), made after the quick digests and on the spot for a chat's papers; tantivy's writer lives only while writing, so two engines on one folder do not lock each other out.
- Vectors only with an embedder (`Knowledge::use_embedder`); without one, search is by words and says `used_vectors: false`. Nothing is downloaded by itself.
- Golden chat set: `fixtures/golden/chat/questions.toml` (P0.C.3).
- best: evidence is positional: a passage that cannot be placed on its page is not indexed — `test:every_passage_is_located_and_snapshotted`
- best: quotes are matched by their letters and digits only, so ligatures, line-end hyphens and quotes do not matter — `test:hyphenation_ligatures_and_quotes_do_not_matter` `test:a_quote_changed_by_a_line_break_or_a_word_is_still_found`
- best: a quote's quads follow its line in either direction — `test:a_right_to_left_quote_is_one_quad_per_line`
- best: words and meaning are fused, then a short list re-ranked by code — `test:what_both_lists_find_comes_first` `test:with_an_embedder_meaning_is_searched_too_and_the_index_is_kept`
- best: the budget is measured, not assumed (100k passages, < 50 ms) — `test:search_over_100k_passages_is_within_budget`
- best: retrieval is measured on the golden set (recall@10, every passage located) — `test:golden_passages_are_located_and_found`
check: `cargo test -p ep-knowledge-core -p ep-knowledge-adapter-tantivy -p ep-knowledge --test passages --test golden_chat` · `cargo test -p ep-knowledge-adapter-tantivy --release --test budget -- --ignored --nocapture`

## #chat Chatting with papers (M6)
tags: chat, paper chat, pdf chat, composer, send key, ctrl+enter, web search, wikipedia, web cites, markdown answer, outside sources, outside the paper, ask the paper, several papers, collection, cite, citation, evidence, find_in_paper, tool, cannot answer, does not say, history, stop, golden chat
connects: #passages #knowledge #inference #search #explain
practice: command engine ai page
- Contract `engines/knowledge/CONTRACT.md` (*Chatting with papers*). Pure: `engines/knowledge/core/src/chat.rs` (exact terms of a question, numbered evidence, cites, number checks). Steps: `engines/knowledge/facade/src/chat.rs`. Kept by Workspace as `chats/<id>.json` (`workspace.save_chat`).
- A question is planned by rules first (`engines/knowledge/core/src/plan.rs`: the paper as a whole, the sections it names, searches in the paper's words); the sections are read by role in reading order, then code searches (passages and exact words). The model then says whether the passages are enough and, if not, what to search, find exactly or read (task `chat.step`, at most 3 rounds), and writes the answer streamed (task `chat.answer`, `[n]` cites). Nothing found → "The paper does not say." without asking a model.
- best: "What is the goal of this paper?" reads the paper's opening and its words for an aim, not "goal" and "paper" — `test:the_goal_of_a_paper_reads_its_opening_and_searches_its_words` `test:the_goal_of_a_paper_is_read_from_its_opening_and_not_searched_on_the_web`
- best: section words name the sections read; a fact question keeps its words — `test:section_words_name_the_sections_to_read` `test:a_fact_question_keeps_its_words_and_a_concept_may_go_to_the_web`
- best: the model says what is missing and the sections it asks for are read — `test:the_model_reads_the_sections_it_asks_for_before_it_answers`
- best: only an answer that is a refusal refuses — `test:only_an_answer_that_is_a_refusal_refuses`
- best: a paper whose bookmarks are only Abstract and Acknowledgments is split by its printed headings ("1 | INTRODUCTION") — `test:a_paper_with_two_bookmarks_is_split_by_its_printed_headings` `test:numbers_with_a_bar_are_headings`
- Measured with Qwen3-4B on the golden chat set (64 questions, 2026-12-13): cites the page 0.94, expected words 0.94, unanswerable 9/9, mean ≈ 13 s an answer (`--ignored` test).
- best: passages get vectors from the embedding model of Inference; its failure leaves search by words — `test:the_embedding_model_of_inference_gives_vectors_and_its_failure_leaves_words` `test:golden_recall_by_words_and_by_meaning`
- best: a closing "The paper does not say." after a real answer is dropped — `test:a_refusal_added_after_an_answer_is_dropped`
- best: an answer cites only what it was shown; a sentence with a number its passage lacks is taken out — `test:an_answer_cites_what_it_was_shown_and_wrong_numbers_are_taken_out` `test:a_number_not_in_its_passage_is_taken_out`
- best: a number about a table stands in the row and column it is said of; "not given" and "for all" are checked too, and the model corrects itself once (`foundation/text/src/tables.rs`) — `test:a_number_of_another_column_is_refuted` `test:a_value_in_the_table_is_not_missing` `test:a_bound_for_all_must_hold_for_all` `test:an_answer_about_a_table_agrees_with_its_cells` `test:an_answer_does_not_wait_for_the_list_of_all_tables`
- best: a row that numbers the columns ("Layer 1 2 3") is the heading, and its columns are named "Layer 5", also "5 layers" — `test:a_row_that_numbers_the_columns_is_the_heading` `test:a_column_known_by_its_number_is_named`
- best: symbols and abbreviations are looked for exactly, and the model may look again — `test:symbols_abbreviations_and_quotes_are_looked_for_exactly` `test:the_model_can_look_for_exact_words_before_it_answers`
- best: what the papers do not say is said, never filled in — `test:what_the_papers_do_not_say_is_said_and_never_filled_in` `test:golden_answers_with_the_real_model`
- best: chats are kept with the library, go on with their history, keep their scope — `test:chats_are_kept_go_on_with_their_history_and_can_be_renamed_and_removed` `test:chats_and_references_are_kept_with_the_library`
- best: without a model, the passages found are still given, marked unsupported — `test:without_a_model_the_passages_found_are_given_as_unsupported`
- best: an answer is seen while it is made — `test:an_answer_is_seen_while_it_is_made`
- Reader: Chat in the right panel, with its own button in the top bar (`ui/reader/src/assistant/ChatPanel.tsx`, state in `chat.ts`, design §17.14): scope menu (this paper, open papers, library), kept chats, streamed answer with Stop, `[n]` chips that open the page and mark the passage (`openCite` in `App.tsx`).
- best: a cite opens its page with the passage marked — `test:a_chip_marks_its_passage` `test:answer_cites_page_2`
- best: Stop keeps what was said, marked stopped — `test:stop_keeps_the_answer_as_stopped`
- best: when the papers cannot answer, outside sources are asked only when allowed and asked for, and the answer is labelled — `test:the_paper_cannot_answer_then_outside_sources_are_asked_only_when_allowed` `test:cannot_answer_then_outside_sources_labelled` (fall-back in `outside` of `engines/knowledge/facade/src/chat.rs`; recorded reply `fixtures/replay/scholar/openalex-search-quantum.json`)
- best: Stop keeps the question and what was said, wherever it lands — `test:a_stopped_question_is_kept` `test:a_question_stopped_while_the_tools_look_is_kept` `test:stop_keeps_the_answer_as_stopped`
- Composer (design §17.18): one card — the way to answer, the Web toggle, the model's name, the round Send/Stop; keys follow Settings → Chat → Send with (`sendKey`, `sends` in `ui/kit/src/settings.ts`).
- best: Ctrl+Enter adds a line and Enter sends, swapped by the setting; the box grows — `test:composer_ctrl_enter_new_line_enter_sends` `test:send_key_follows_the_setting`
- Web (`ChatRequest.web`): Wikipedia, OpenAlex and Semantic Scholar beside the passages, numbered after them, cited as `WebSource` in the web colour (`web_texts` in `engines/knowledge/facade/src/chat.rs`; Wikipedia in `engines/knowledge/adapters/scholar/src/sources.rs` and `parse.rs`; recorded replies `fixtures/replay/scholar/*-pinn.json`).
- best: the web is asked only with Web on and the network allowed, numbered after the passages and cited apart — `test:web_texts_are_numbered_after_the_passages_and_cited_apart` `test:wikipedia_gives_the_introduction_of_the_pages_found_in_search_order` `test:web_toggle_allows_the_network_and_turns_off` `test:web_answer_formatted_and_cites_the_web_apart`
- best: a Markdown answer keeps its shape when checked, and what cites nothing is counted and marked — `test:a_markdown_answer_keeps_its_shape_and_counts_what_cites_nothing` `test:a_table_row_with_a_number_from_nowhere_is_taken_out` `test:cites are read in every form, and what states something without one is found`
- Facts | Understanding (`ChatRequest.mode`, Knowledge contract *Chatting* 8, design §17.19): Understanding gives the model the stored digest — the paper's and its sections' summaries — before the passages, and does not refuse before the model; the segmented choice sits in the composer apart from Web.
- best: what the paper never words as asked is answered from its understanding, labelled, and Facts still refuses — `test:understanding_answers_from_the_paper_as_a_whole` `test:understanding_answers_what_was_the_goal`
- best: the choice is apart from Web and kept — `test:answer_mode_switch_apart_from_web_and_kept`
- Model button (design §17.19): *Model* with a dot — green on the graphics card, amber on the processor, half and half partly, blinking while it loads; a click lists the models (the one picked goes first) and opens AI model settings; Web is its globe alone in a narrow composer.
- best: the model button says where the model runs and lists the models — `test:model_button_shows_where_it_runs_and_lists_models`
check: `cargo test -p ep-knowledge --test chat --test golden_chat --test outside --test web` · `EP_LLM_DIR=… cargo test -p ep-knowledge --test golden_chat -- --ignored --nocapture` · `node e2e/chat.mjs <reader.exe> <scratch> <out>`

## #references References and scholarly sources (M6)
tags: references, bibliography, citation card, cite, doi, arxiv, openalex, semantic scholar, crossref, europe pmc, scholar, citing papers, related papers, open access, free copy, download, web address, from the web, network, network log, replay
connects: #knowledge #objects #models
practice: command engine data page
- Contract `engines/knowledge/CONTRACT.md` (*References*). Sources: `engines/knowledge/adapters/scholar` (`parse.rs` reads each source into one `Work`, `client.rs` the one client — rate limits, 7-day cache under `index/scholar/`, retries, log — `sources.rs` what is asked in which order, `http.rs` HTTPS with rustls). Engine: `engines/knowledge/facade/src/references.rs`. Kept with the paper as `references/<paper>.json` (`workspace.save_references`).
- Off until the person allows it (`knowledge.set_network`, kept as `knowledge.json` in the app's config folder); network commands use the `scholarly` permission and the engine answers `network_off` until allowed.
- Recorded replies: `fixtures/replay/scholar/` (hand-made in each source's shape; `EP_SCHOLAR_REPLAY` makes the app use them).
- Reader: citation card in `ui/reader/src/intel/Peek.tsx` with `references/WorkView.tsx`; panel `references/ReferencesPanel.tsx` (left panel); Settings → `references/ScholarlySources.tsx`; state `references/state.ts`; design §17.15.
- best: every source is read into one shape, from recorded replies — `test:a_doi_is_read_from_crossref_and_openalex_into_one_work` `test:an_arxiv_id_is_read_from_the_atom_feed` `test:europe_pmc_is_read_with_its_free_copy`
- Measured offline on the 19 fixture papers: 1 345 entries, 11 % with a DOI or arXiv id, 99 % with a title — `test:resolution_rate_on_the_fixture_papers` (`--ignored`).
- best: a found title is taken only when it is the same work — `test:a_title_is_taken_only_when_it_matches`
- best: one client: cache, rate limits, retries, a log of every request — `test:answers_are_cached_and_sources_asked_no_faster_than_they_allow` `test:a_failing_source_is_tried_again_then_given_up`
- best: nothing is asked online until the person allows it — `test:references_are_known_offline_and_looked_up_only_when_allowed` `test:references_listed_offline_and_nothing_asked`
- best: a copy is downloaded only by the person and only when it is open access — `test:a_copy_is_fetched_only_when_it_is_open_access`
- From the web (Ctrl+Shift+O; design §17.22): `ui/reader/src/shell/FromWeb.tsx`, `from-web.ts` (address or DOI, which words for which failure). A DOI goes to `knowledge.find_work` and `knowledge.fetch_fulltext`; an address to the host's `download_pdf` (`hosts/reader/src-tauri/src/shell.rs`). What is a PDF and which PDF a page names: `foundation/text/src/webpage.rs`.
- best: a paper is had by its DOI, with its details, from whichever open copy answers — `test:a_doi_is_found_and_its_open_copy_added_with_its_details` `test:a_doi_is_given_and_the_paper_opens` `test:a_paper_of_the_library_is_opened_by_its_doi`
- best: the link of a paper's page leads to its PDF, a web page is never kept as one, and a failure says which — `test:a_paper_s_page_leads_to_its_pdf_and_a_failure_says_which` `test:a_page_names_its_pdf` `test:what_goes_wrong_is_said_in_the_dialog`
- best: every request is visible in Settings — `test:settings_lists_every_request`
- best: every request of the app is in the network log, also to remote models and downloads, also when it fails, and without a key — `test:requests_made_elsewhere_are_in_the_log_newest_first` `test:only_requests_to_other_computers_are_reported_also_when_they_fail` `test:a_download_that_fails_is_reported_too` `test:an_address_is_kept_without_what_could_be_a_secret`
check: `cargo test -p ep-knowledge-adapter-scholar` · `cargo test -p ep-knowledge --test references` · `node e2e/references.mjs <reader.exe> <scratch> <out>`

## #cite Citing and reference files (C1)
tags: cite, citation, style, APA, IEEE, Chicago, ACS, Vancouver, Harvard, MLA, BibTeX, RIS, CSL-JSON, EndNote, export
connects: #references #library
practice: command engine dialog
- Engine `engines/publishing` (contract `CONTRACT.md`): `publishing.cite` and `publishing.export`. Hand-written styles in `core/src/styles.rs`, names in `core/src/names.rs`, details read from a printed entry or a PDF subject line in `core/src/details.rs`, files in `core/src/export.rs`.
- Reader: *Cite* in a paper's menu (`ui/reader/src/shell/LibraryView.tsx`) and on every reference card (`ui/reader/src/references/WorkView.tsx`) open `ui/reader/src/references/CiteSheet.tsx`; helpers in `cite.ts`. Files are written by the host's `save_text_file`.
- best: every style and every format has a snapshot (`engines/publishing/core/tests/snapshots/`; `EP_UPDATE_SNAPSHOTS=1` rewrites them) — `test:every_style_matches_its_snapshot` `test:every_format_matches_its_snapshot`
- best: Persian and other non-Latin names and titles are kept as written, never cut into initials — `test:persian_titles_and_names_are_kept_as_written` `test:persian_names_and_organisations_are_kept_whole`
- best: BibTeX keys are `surnameYEARfirstword` and told apart with a letter — `test:keys_are_stable_and_told_apart`
- best: a paper, an entry of its reference list and a matched work are all citable; what is missing is read from the printed entry — `test:a_library_paper_and_a_reference_are_cited_and_exported` `test:details_are_read_from_the_printed_entry`
- best: copied citations keep their italics, and the entry's HTML is read as runs, never as a page — `test:an entry's italics and bold are runs of text, and its escapes are undone`
check: `cargo test -p ep-publishing-core -p ep-publishing` · `pnpm --filter @quodpaper/reader-ui test`

## #terms Where a term is used, narrow judges (M6)
tags: term, where is it used, where else, used elsewhere, definition, defined, abbreviation, written-out form, per page, occurrences, judge, judges, yes or no, threshold, labels, agreement
connects: #passages #search #knowledge #inference
practice: command engine ai page
- Contract `engines/knowledge/CONTRACT.md` (*Where a term is used*, *Judges*). Term usage: `engines/knowledge/facade/src/terms.rs` (`forms` adds the abbreviation or written-out form, one `document.search` for all forms, references left out, definitions first). Judges: assets `engines/knowledge/judges/<name>.toml` with hand labels `<name>.labels.toml` in QuodLab `quality/judges/` (ADR-018, test needs `EP_QUALITY_DIR`), read by `engines/knowledge/facade/src/judges.rs` (grade 0–3 with a schema, task `judge.<name>`).
- Reader: *Where is it used* on the selection bar (`ui/reader/src/annotations/SelectionBar.tsx`, `usageSelection` in `viewer/Viewer.tsx`) opens `ui/reader/src/intel/TermPeek.tsx` (design §17.16).
- best: a term is looked for with its abbreviation, page by page, definitions first — `test:a_term_is_looked_for_with_its_abbreviation` `test:a_term_is_found_with_its_written_out_form_page_by_page` `test:term_usage_lists_every_place`
- best: a judge's grade becomes yes or no at its versioned threshold — `test:a_grade_becomes_yes_or_no_at_the_threshold` `test:every_judge_asset_reads`
- Measured with Qwen3-4B: the judges agree with the hand labels 0.97 (31 of 32).
- best: judges are measured against hand labels with the real model — `test:judges_agree_with_the_labels`
check: `cargo test -p ep-knowledge --test terms --test judges` · `EP_LLM_DIR=… cargo test -p ep-knowledge --test judges -- --ignored --nocapture` · `node e2e/references.mjs <reader.exe> <scratch> <out>`

## #provenance History of a paper: what AI said and what changed (M6)
tags: provenance, history, history panel, steps, branch, branches, marks, back to here, go back, version tree, photoshop history, git-like, memory, forget, delete history, correct, correction, edit memory, what ai said, model, assets, prompts, sources, annotation changes, audit
connects: #chat #explain #annotations #knowledge #library
practice: command engine ai page
- Contracts: `engines/knowledge/CONTRACT.md` (*Provenance*), `engines/workspace/CONTRACT.md` (`workspace.add_provenance` …). Store: `engines/workspace/facade/src/provenance.rs` (`provenance/<id>.json` in the library folder). Recording: `engines/knowledge/facade/src/provenance.rs` (chat turns from `finish` in `chat.rs`; `understanding.explained` and `document.annotations_changed` with `changes`, listened to from `register`).
- Reader: `ui/reader/src/history/HistoryPanel.tsx` (left panel, opened by *History* in the top bar beside undo and redo; design `docs/design/history-2026-12-14.md`): *Edits* — the annotation history as steps, oldest first, the state highlighted, undone steps dimmed; a click shows the annotation (`goToPlace`), *Back to here* (`goToStep` in `annotations/state.ts`), marks, other branches (`history/tree.ts`: `lineOf`, `rowsOf`, `branchesAt`). *AI* — what AI said; a question or answer opens its chat (`openChat`, `openAssistant` in `shell/frame.ts`), an explanation or summary its page; corrected, never deleted from the panel (`knowledge.forget` stays for privacy).
- Annotation tree: Document engine `engines/document/facade/src/annotations.rs` (migration 2: `annotation_step`, `annotation_head`, `annotation_left`, `annotation_mark`; `move_to` undoes up to the common ancestor and redoes down); `document.annotations_history`, `annotations_goto`, `annotations_mark` (document contract 0.7.0).
- best: every AI output and annotation change is kept with model, prompts and sources, and can be corrected and deleted — `test:every_ai_output_and_annotation_change_is_kept_and_can_be_corrected_and_deleted`
- best: the store lists newest first, keeps a correction beside the original, deletes only after approval — `test:provenance_is_kept_listed_newest_first_corrected_and_forgotten`
- best: edits are a tree — going back and editing starts a branch, any step can be the state, Undo and Redo follow the branch left, steps can be marked, an older line migrates — `test:history_is_a_tree_with_branches_and_marks` · `test:an_older_history_becomes_a_line`
- best: the line through the state and its branch points, pure — `test:the line runs from the paper as opened through the state to the end of its branch` · `test:rows say what is done, the state and what was undone, and where it branches` · `test:the other branches are listed by their end`
- best: the person sees steps, goes back, branches, marks, and opens what AI said — `test:edits_are_steps_oldest_first` `test:a_step_shows_its_annotation` `test:back_then_on_makes_a_branch_and_nothing_is_lost` `test:a_step_is_marked` `test:ai_entries_apart_corrected_never_deleted` `test:a_question_opens_its_chat`
- best: entries of one moment are all kept, and a question or answer names its chat (older entries are found by their words) — `test:entries_of_one_moment_have_their_own_ids` `test:every_ai_output_and_annotation_change_is_kept_and_can_be_corrected_and_deleted`
check: `cargo test -p ep-knowledge --test provenance` · `cargo test -p ep-workspace --test folders` · `cargo test -p ep-document --test annotations` · `node --test ui/reader/tests/history-tree.test.mjs` · `node e2e/history.mjs <reader.exe> <scratch> <out>`

## #inference Language models (M5)
tags: inference, llm, model folder, search models, suggestion, order, first choice, second choice, fallback, memory full, vram, keep ready, slow, gguf, llama.cpp, sidecar, qwen, replay, schema, vulkan, cuda
connects: #explain #bus #natives #models
practice: engine ai file setting
- Contract `engines/inference/CONTRACT.md`; decision `docs/adr/ADR-005-local-model-runtime.md`. Qwen3-4B Q4_K_M is suggested with and without a graphics card.
- `llama-server` is a child on 127.0.0.1, random port, one-time key, started through the Job Object spawner so it ends with the app (`engines/inference/adapters/llamacpp/src/lib.rs`; HTTP in `http.rs` beside it).
- Paper text goes only into the labelled DATA section (`prepare` in `engines/inference/core/src/lib.rs`); prefill is a trailing assistant message; a schema is enforced, checked, retried once.
- Models are found by themselves: folders and their sub-folders, each GGUF recognised by its header (`engines/inference/core/src/gguf.rs`, `engines/inference/facade/src/catalog.rs`); one model answers everything, in the user's order (`engines/inference/facade/src/select.rs`, `ui/reader/src/shell/LanguageModels.tsx`), by the free memory (`engines/inference/adapters/llamacpp/src/devices.rs`, what others use: `foundation/os-windows/src/machine.rs`). Choices: `llm.json` in the app's models folder.
- `Replay` answers recorded tasks in tests and fails on unknown ones. Live test: set `EP_LLM_DIR` to a folder with a known GGUF.
- Embeddings: `inference.embed` runs an embedding GGUF from the model folders on its own CPU `llama-server` (`--embeddings`), stopped when unused (`engines/inference/facade/src/embed.rs`; family words in `engines/inference/core/src/embed.rs`). The app's model: e5-small-v2 Q8_0 (English).
- best: each embedding family gets its own words; long texts are cut — `test:each_family_gets_its_own_words_and_long_texts_are_cut`
- best: a text of more tokens than the model reads is cut by the model's own count and costs no other text its vector; a larger batch does not help beyond the model's 512 — `test:a_text_too_long_for_the_model_costs_no_text_its_vector` `test:live_a_text_too_long_for_the_model_is_read_as_far_as_it_goes`
- best: the smallest embedding model is used, never a chat model — `test:the_smallest_embedding_model_is_used_never_a_chat_model`
- best: embeddings go through the bus; no model is said plainly — `test:embeddings_go_through_the_bus_with_their_family_words` `test:embedding_answers_are_unit_vectors_in_the_order_of_the_texts`
- best: the real embedding model puts a paraphrase nearest — `test:live_embeddings_put_a_paraphrase_nearest`
- best: paper text is data, never instructions, and cannot close its own section — `test:data_is_a_labelled_section_after_the_question`
- best: structured output is valid or the call fails — `test:schema_is_retried_once_then_fails`
- best: local-only text never goes to a remote backend — `test:local_only_never_goes_to_a_remote_backend`
- best: the runtime listens on this machine only, with its own key — `test:the_sidecar_is_loopback_only_with_its_own_key`
- best: a dead runtime is restarted once, then the call fails — `test:a_dead_sidecar_is_restarted_once`
- best: a model stopped on purpose stays stopped, also when its warm-up comes late — `test:a_stopped_model_is_not_started_by_a_late_question`
- best: its output is read defensively; letters split between reads stay whole — `test:sse_lines_are_read_defensively` `test:letters_split_between_reads_stay_whole`
- best: the state can be asked while a model runs — `test:models_and_status_answer_while_a_model_runs`
- best: models are found wherever they are in the folder, by what they are — `test:models_in_sub_folders_are_found_by_what_they_are` `test:folder_is_searched_with_its_sub_folders`
- best: a file from outside is untrusted: broken headers are errors, never crashes — `test:broken_headers_are_errors_never_crashes`
- best: the model measured to answer right is suggested, with a graphics card or without; a small one that answers badly is not put first — `test:the_measured_model_is_suggested_on_every_machine` `test:without_the_first_the_largest_smaller_model_is_next`
- best: the setup suggests the measured model when memory allows, although it is slow without a card; its ratings are about speed (`hosts/reader/src-tauri/src/models.rs`, design `docs/design/first-run-setup.md`) — `test:with_enough_memory_the_measured_model_is_suggested_although_it_is_slow`
- What a small model can get wrong is said where one is chosen, once: `ui/reader/src/shell/LocalWarning.tsx`.
- best: the order is kept, and gone models are left out — `test:the_order_is_kept_and_can_be_automatic_again` `test:the_users_order_is_followed_and_gone_models_are_left_out`
- best: one model for all work, loaded once, ready before it is asked — `test:one_model_answers_every_task_and_stays_loaded` `test:a_model_is_made_ready_before_it_is_asked` `test:the_model_stays_ready`
- best: memory is measured, other programs count, the next model takes over and says why — `test:a_full_memory_means_the_next_model` `test:memory_that_comes_free_late_is_waited_for` `test:what_other_programs_use_counts` `test:a_model_that_does_not_start_gives_way_to_the_next`
- Graphics card (design §17.19): `Choices.no_gpu` keeps the model on the processor (`inference.choose { use_gpu }`, a running model starts again); `Status.place` says all, part or none on the card; every layer is forced onto the card only when the whole model fits the free memory measured.
- What a service uses is counted for each paper and held to its limit (`engines/inference/facade/src/usage.rs`, `LlmRequest.papers`, ADR-020): own work stops, a person is asked (`ui/reader/src/shell/PaperLimitAsk.tsx`). The kinds of work, in the steps of connecting and on the page, are in `ui/reader/src/shell/Work.tsx`.
- best: a paper's use is counted, and at its limit own work stops and a person is asked — `test:what_a_service_uses_is_counted_for_the_papers` `test:at_the_limit_own_work_stops_and_the_person_is_asked`
- best: the card can be turned off, and the status says where the model is — `test:the_graphics_card_can_be_turned_off_and_the_status_says_where_the_model_is`
- best: an answer with a schema starts at once; a cut answer gets more room — `test:sse_lines_are_read_defensively` `test:schema_is_retried_once_then_fails`
- best: background answers give way at once — `test:a_background_answer_gives_way_to_a_person_and_is_begun_again`
- best: tests never reach a real model by accident — `test:replay_answers_recorded_tasks_and_refuses_others`
check: `cargo test -p ep-inference-core -p ep-inference-contract -p ep-inference-adapter-llamacpp -p ep-inference` · `node e2e/models.mjs <reader.exe> <scratch> <out>` · `node e2e/service.mjs <reader.exe> <scratch> <out>`

## #explain Explain a selection (M5)
tags: explain, understanding, draft, check, evidence, double-click, card
connects: #inference #search #text #viewer #annotations #objects
practice: ai popup command
- Contract `engines/understanding/CONTRACT.md`; code `engines/understanding/facade/src/lib.rs`: streamed draft while the paper is searched, then a check that says OK or corrects. Prompts are the measured ones of spike S3.
- Status is honest: checked, corrected or unchecked. Quotes are kept only when verbatim on their page.
- Interface rules: design language §11.
- best: a wrong draft is corrected from the paper; the status is never better than the check — `test:a_wrong_draft_is_corrected_from_the_paper` `test:no_passages_leaves_it_unchecked` `test:a_vague_check_leaves_it_unchecked`
- best: every quote stands on its page, word for word — `test:quotes_are_verbatim`
- best: Stop stops the model, not only the card — `test:cancelling_explain_cancels_the_model` `test:stop_ends_the_answer`
- best: no model: a double-click stays quiet, the button explains — `test:no_model_is_quiet_then_clear`
- An abbreviation begins with the paper's own words (`foundation/text/src/abbreviations.rs`, one finder for all engines): the model's check let wrong expansions pass (golden set, 2026-11-25).
- best: an abbreviation stands for what the paper says — `test:an_abbreviation_is_spelled_as_the_paper_does` `test:nothing_is_made_up`
- Golden set with the real models: `fixtures/golden/explain.toml`, ignored test `the_golden_set`.
- best: the card never covers its word — `test:card_does_not_cover_the_word`
- best: the model process ends with the app — `test:model_process_ends_with_the_app`
check: `cargo test -p ep-understanding` · `node e2e/explain.mjs <reader.exe> <scratch> <out>`

## #objects Explain a figure, table, equation or paragraph; the right-click menu (M5)
tags: right click, context menu, figure, table, equation, symbols, units, ask a table, vision, picture, consent, simpler, deeper, golden
connects: #explain #inference #labels #equations #viewer
practice: ai popup command
- Contract `engines/understanding/CONTRACT.md` (objects on the page); code `engines/understanding/facade/src/objects.rs` and `equations.rs`, `figures.rs`, `tables.rs` beside it; pure parts in `engines/understanding/core/src/` (table, symbols, latex, formula, units, numbers, abbreviations, written). Prompts: `engines/understanding/facade/assets/explain.toml`.
- The window: `ui/reader/src/viewer/Viewer.tsx` (menu), `ui/reader/src/intel/objects.ts` (what is under the pointer), `ui/reader/src/assistant/explain.ts`, `ui/reader/src/intel/TableView.tsx`. Rules: design language §17.13.
- Code computes, the model says what is meant: a table question becomes a plan of names that exist; symbols, units and numbers are checked by code.
- Looking at pictures: `engines/inference/facade/src/vision.rs`; the answering model leaves the card for it and comes back.
- best: a table's answer comes from its cells and names them — `test:a_table_answers_with_its_cells` `test:what_cannot_be_computed_is_refused` `test:a_table_answers_from_its_cells` `test:sorting_keeps_the_marks`
- best: a number that does not stand in what the model was given takes its sentence with it — `test:a_number_from_nowhere_is_left_out`
- best: an abbreviation in an answer is the paper's — `test:abbreviations_stand_for_what_the_paper_says` `test:an_answer_says_what_the_paper_says`
- best: no raw LaTeX in an answer, also while it streams — `test:formulas_are_shown_as_letters` `test:a_formula_that_has_begun_waits_for_its_end`
- best: a meaning is the paper's, word for word — `test:a_meaning_from_the_model_is_kept_only_when_it_stands_in_the_paper` `test:a_where_sentence_gives_every_symbol` `test:a_star_makes_another_symbol` `test:a_word_is_no_symbol_of_an_equation`
- An equation whose reading is not proven (0.3.1) is told to the model as such, with the text of the PDF beside it; `compare` names it, and the card and *Continue* in the notes link to it on the page.
- best: a misread formula never comes back as a fact — `test:a_wrong_reading_does_not_come_back_as_a_plain_statement` `test:a_misread_equation_is_told_as_such_and_named_with_the_suggestion` `test:a_suggestion_names_the_unproven_equations_it_may_rest_on`
- best: units agree only when every term is known — `test:units_that_agree_and_units_that_do_not` `test:what_is_not_known_is_not_judged`
- best: nothing is said where the paper says nothing — `test:nothing_is_made_up_where_the_paper_says_nothing`
- best: a picture is looked at with consent, asked once a paper, and kept — `test:pictures_are_looked_at_with_consent_and_kept` `test:an_early_end_loses_nothing` `test:looking_needs_a_yes` `test:asked_once_a_paper`
- best: the menu is about what is under the pointer, short, and without AI rows when there is no model — `test:the_menu_is_about_what_is_under_the_pointer` `test:short_menus_at_once` `test:no_ai_rows_without_a_model`
- best: simpler and deeper answer in the same card — `test:simpler_and_deeper_in_the_same_card` `test:simpler_and_deeper_add_to_what_the_model_is_told`
check: `cargo test -p ep-understanding-core -p ep-understanding` · `node e2e/objects.mjs <reader.exe> <scratch> <out>`

## #orchestration Tools over papers, for the chat, the Lab and MCP
tags: orchestration, harness, tools, use_tool, gather, facts, trace, tool choice, table tool, compute, define, exact words, mcp, agents, lab, number questions
connects: #knowledge #objects #inference #golden
practice: engine command ai longwork test
- Design `docs/design/harness-2026-12-22.md`; contract `engines/orchestration/CONTRACT.md`. Crates: `contract`, `core` (pure: `route.rs` rules, `fit.rs` which table, `cells.rs` a table written out), `facade` (`tool.rs` the `Tool` trait, `tools.rs` the five tools, `lib.rs` gather and chat).
- It stands above every engine and acts only over the bus; none may use it. Hosts and the Lab add tools with `Orchestration::add_tool`.
- `ep-mcp` (`hosts/mcp`) offers `tools`, `use_tool` and `gather` over the whole library; reads of the engines behind them are not offered twice.
- Questions on numbers in tables: `fixtures/golden/chat/numbers.toml`, measured by `engines/orchestration/facade/tests/numbers.rs` (`--ignored`; `reading` without a language model, `answers` with one, `ordinary` the chat's other golden questions with and without the tools). Results: §8 of the design.
- What we say in public about accuracy and memory: `docs/accuracy.md` (measure again when the chat, the tools or the suggested models change). Memory of the running app with a model on the processor: `e2e/memory.mjs`.
- best: a table is found by the names asked for, and its cells come with their row, column and page — `test:a_table_is_found_by_the_names_asked_for`
- best: what could not be looked at is "unavailable", never "nothing" — `test:what_cannot_be_looked_at_is_not_called_absent`
- best: a difference is computed by code, not written by the model — `test:a_difference_is_computed_by_code`
- best: rules choose the tools; the model only when they found nothing, from a closed list — `test:the_model_chooses_only_when_the_rules_found_nothing_and_only_from_the_list`
- best: a fact of a paper outside the chat stays out of it — `test:a_fact_of_another_paper_stays_out_of_the_chat` `test:the_chat_answers_from_the_facts` `test:quick_read_gathers_nothing`
- best: a model is asked for another tool only when a question surely needs one; everyday words cost nothing — `test:an_unsure_question_costs_no_model` `test:every_question_on_numbers_looks_at_the_tables`
- best: an answer keeps what the tools did, also that one could not look — `test:an_answer_says_what_was_looked_at`
- best: that no table could be read is said only when the question surely needed one — `test:a_table_perhaps_needed_is_kept_as_unsure` `test:unread_tables_are_said_only_for_a_question_on_them`
- The Reader asks through `orchestration.chat` (`ui/reader/src/assistant/chat.ts`).
- best: an agent searches the whole library and gets pages; the chat is not offered to it — `test:an_agent_searches_the_whole_library_and_gets_pages` `test:lists_only_safe_reads_and_calls_them`
- What is kept offline is not searched by an agent's tools and does not hide the rest: `Gap::narrow` names the open papers (`hosts/mcp/src/offline.rs`), same test.
check: `cargo test -p ep-orchestration -p ep-orchestration-core -p ep-mcp` · `node e2e/memory.mjs <reader.exe> <scratch> <out>`

## #connections Connections between papers (Stage E)
tags: connections, edges, graph, related papers, methods, equations, other names, knowledge packs, wikipedia, method registry, signatures, wiki-pack, pack builder, embeddings, profiles, method cards, explanations, sources, connected panel, library map, 3d map, discover, citation graph, references and citations
connects: #golden #knowledge #references #equations #inference
practice: engine command data panel dialog setting ai longwork
- Design `docs/design/connections-2026-12-16.md`; plan §8b of `docs/design/plan-2026-12-12-m6-m8.md` (steps E0–E12). Contract `engines/connections/CONTRACT.md`.
- Built (2026-12-25): a faster library map and Discover made ahead — the problems and their solutions in `docs/design/faster-map-2026-12-24.md`; the rest of the app, tried control by control (problems 8–37), in `docs/design/app-audit-2026-12-25.md` and `docs/design/app-audit-controls-2026-12-25.md`; rules, test cases and phases for all 37, and the state of each, in `docs/design/app-fix-plan-2026-12-25.md`; every control again after the fixes in `docs/design/app-controls-after-fixes-2026-12-25.md`.
- Crates under `engines/connections/`: `contract` (types and command names), `core` (pure: `ports.rs`, `fake.rs`, `conformance.rs`, `graph.rs`, `signature/`, `pack/`, `names.rs`, `profile.rs`, `registry.rs`, `fuse.rs`, `card.rs`, `explain.rs`, `own.rs`, `ladder.rs`), `adapters/store` (the engine's SQLite tables, per project), `adapters/pack` (writes and reads one knowledge pack; `shelf.rs`, the installed packs), `facade` (`gather.rs` reads a paper through the other engines, `link.rs` makes the registry and the edges, `kept.rs` keeps the maps that were made, `model.rs` cards and explanations, `sources.rs` the source ladder). On the buses of the Reader and the CLI.
- It sits above Document, Understanding, Knowledge, Inference and Workspace (`xtask/src/layout.rs`): it reads them through their contracts, and none of them may use it.
- Every port has a fake in `core/src/fake.rs`, and one conformance suite (`core/src/conformance.rs`) runs against the fake and the real adapter.
- Proven equations and those a model looked at link papers (0.3.1, `gather.rs::may_join`, ADR `docs/adr/ADR-020-one-service-for-all-work.md`); `facade/src/enhance.rs` corrects up to three of a paper by itself, after one yes, with a model that keeps the meaning in its check, up to the limit of the paper; the window shows it in `ui/reader/src/connections/Enhancing.tsx`.
- best: how a formula is set neither makes nor breaks a link, and another meaning is another form — `test:how_a_formula_is_set_neither_makes_nor_breaks_a_match` `test:another_meaning_is_another_form`
- best: an equation that is neither proven, nor looked at by a model, nor edited or confirmed by the person links nothing, a link says when it rests on an unproven one, and nothing is sent by itself without a yes, a model that keeps the meaning and room under the limit — `test:unproven_equations_are_left_out_and_a_later_proof_or_the_reader_s_word_is_taken_over` `test:proven_ones_and_those_a_model_or_a_person_looked_at_are_used` `test:nothing_is_sent_before_the_person_said_yes` `test:without_a_model_that_keeps_meaning_only_proven_equations_are_used` `test:what_a_model_that_keeps_meaning_looked_at_is_used_and_called_not_proven` `test:the_limit_of_a_paper_and_papers_kept_offline_hold` `test:at_most_three_of_a_paper_and_the_ones_named_most_first`
- Pack pages near a paper (`engines/connections/facade/src/near.rs`): one pass over a pack for all paragraphs (`Pack::nearest_all`), kept per paper with its profile and the content of each pack; only a new or replaced pack is searched — `test:one_pass_finds_the_same` `test:the_panel_opened_again_searches_nothing` `test:a_new_pack_is_searched`
- best: the engine sits above the engines it reads, and none of them may use it — `test:connections_sits_above_the_engines_it_reads`
- best: fakes and real adapters keep the same promises — `test:memory_tables_keep_the_tables_promises` `test:store_tables_keep_the_tables_promises` `test:fixed_packs_keep_the_shelf_promises` `test:the_pack_folder_lists_packs_by_their_manifests`
- best: the engine's tables survive a restart — `test:store_tables_survive_a_reopen`
- best: edges come strongest first, ties by id, filtered as asked; an empty engine answers empty — `test:related_edges_are_the_strongest_of_that_paper_first` `test:equal_confidence_is_ordered_by_edge_id` `test:the_graph_keeps_only_what_the_filters_allow` `test:an_empty_engine_answers_empty` `test:kept_edges_come_back_strongest_first_and_filtered`
- best: errors follow the contract, through the bus, with fakes and with the store — `test:errors_follow_the_contract` `test:a_method_node_comes_back_with_its_names`
- Equation signatures (E2): `engines/connections/core/src/signature/` — `latex.rs` reads the formula (its own reader: a core uses only its own contract), `mod.rs` gives roles, the normal form, class, family and reduced forms, `tree.rs` the tree edit distance. Contract section *Equation signatures*.
- best: one equation in any notation has one normal form, and named reductions join families (steady heat → Laplace, Poisson with s = 0 → Laplace, Helmholtz with k = 0 → Laplace) — `test:laplace_from_nabla_delta_and_the_sum_of_second_derivatives` `test:heat_in_other_notations_has_one_form` `test:heat_transient_and_steady_reduce_to_laplace` `test:poisson_without_its_source_is_laplace` `test:helmholtz_with_k_zero_is_laplace`
- best: every family has its test, and unrelated equations are not matched — `test:wave_is_hyperbolic_and_its_steady_state_is_laplace` `test:advection_diffusion_with_a_velocity_field` `test:burgers_is_nonlinear_in_both_notations` `test:navier_stokes_and_stokes_name_velocity_and_pressure` `test:schrodinger_keeps_its_imaginary_unit` `test:odes_are_initial_value_problems` `test:eigenproblems_linear_systems_and_least_squares` `test:unrelated_equations_are_not_matched` `test:matches_go_through_shared_forms_then_the_family`
- best: the signature hash is stable across builds; what is no equation is refused — `test:the_hash_is_stable_across_builds` `test:what_is_no_equation_is_refused` `test:tree_edit_distance_counts_the_changed_nodes`
- Knowledge packs (E6 part, built ahead on 2026-12-16): format 1 in `contract/src/pack.rs` (contract section *Knowledge packs*); `core/src/pack/` cuts a page's wikitext into sections with roles, prose paragraphs, formulas, links and relation sentences; `adapters/pack` writes a pack (manifest last, SHA-256 of every file) and opens it (hashes checked, exact nearest search). The builder is `cargo xtask wiki-pack` (`xtask/src/wiki_pack/`): `plan`, `select` (the only step that downloads, and only with `--network`; two stages: classes and short descriptions of every title, full text only for candidates), `build`, `sample` (the hand-written pages of `fixtures/packs/sample/`), `check`. The Core scope is `engines/connections/packs/core.toml`; design §9.8.
- best: a page is cut into roles, prose paragraphs and formulas, with relation sentences quoted word for word — `test:a_page_is_cut_into_roles_paragraphs_and_formulas` `test:links_come_once_with_the_relation_a_sentence_states` `test:relation_phrases_need_the_page_as_their_subject` `test:headings_map_to_roles` `test:markup_becomes_plain_text` `test:bold_and_italic_marks_never_stay_in_the_text` `test:broken_markup_does_not_stop_the_cut`
- best: a pack opens only as written: hashes, counts and format checked; nearest paragraphs first — `test:a_written_pack_opens_with_the_same_records` `test:the_nearest_paragraphs_come_first` `test:a_changed_byte_or_a_missing_file_is_refused` `test:content_that_does_not_hang_together_is_not_written` `test:a_newer_format_is_refused`
- best: the builder keeps method pages by the scope's rules, says why, and builds a pack that checks — `test:wiki_pack_keeps_method_pages_and_says_why` `test:wiki_pack_rules_follow_the_scope` `test:wiki_pack_rules_keep_what_a_person_keeps` `test:wiki_pack_reads_what_a_page_says_it_is` `test:wiki_pack_fetches_text_only_for_stage_a_candidates` `test:wiki_pack_stage_a_reads_classes_titles_and_descriptions` `test:wiki_pack_broad_trees_go_less_deep` `test:wiki_pack_builds_the_sample_pack` `test:the_core_scope_reads`
- best: the builder never downloads without `--network`, follows `continue`, waits on 429 and `maxlag`, and caches answers — `test:wiki_pack_never_downloads_without_the_flag` `test:wiki_pack_api_follows_continue_and_reads_members` `test:wiki_pack_api_merges_pages_and_reads_items` `test:wiki_pack_api_waits_when_asked_and_caches_answers` `test:wiki_pack_api_reads_heads_without_text` `test:wiki_pack_reads_http_heads_and_encodes_values` `test:wiki_pack_cuts_a_too_long_paragraph_on_a_word`
- E3–E10 (design §16): a paper's profile (`core/src/profile.rs`: paragraphs with roles, signed equations from formulas, text lines and named equations, method mentions by known names and by shape, terms, source keys; the facade embeds paragraphs with the library's embedding model), the method registry (`registry.rs`: pack pages, redirects and relations, the papers' "also known as" sentences), channels and fusion into typed edges (`fuse.rs`), method cards and one-sentence explanations whose quotes are checked (`card.rs`, `explain.rs`), the source ladder (`ladder.rs`, `facade/src/sources.rs`). Measured with `cargo xtask eval connections` (design §16.10).
- best: names are keyed the same in every spelling; a method is found by its shape only when the paper means it — `test:keys_ignore_case_hyphens_plurals_and_the` `test:titles_are_alike_by_their_words` `test:method_names_are_found_by_their_shape_with_their_abbreviation` `test:a_shape_named_once_is_no_mention_and_soft_hyphens_join_words` `test:known_names_are_found_whatever_their_spelling` `test:sentences_do_not_end_at_abbreviations`
- best: a profile keeps where each thing is said: citations of the sentence, named equations signed to their family, sources, terms, roles — `test:a_mention_carries_the_citations_of_its_sentence` `test:named_equations_sign_and_steady_heat_meets_laplace` `test:every_named_form_signs_to_its_family` `test:references_become_source_keys` `test:terms_count_words_and_pairs_without_stop_words` `test:section_roles_come_from_knowledge_and_headings`
- best: the registry joins names only on a stated sentence, and keeps two pages two — `test:pack_pages_are_nodes_and_redirects_their_names` `test:a_pack_sentence_relates_two_pages` `test:mentions_of_two_papers_meet_on_one_node` `test:a_papers_sentence_joins_two_names` `test:a_papers_sentence_states_a_special_case` `test:two_pack_pages_said_to_be_one_stay_two_and_are_related`
- best: the two cross-field pairs connect for the stated reason, meaning alone never says more than related, an equation named in passing connects nothing — `test:bem_for_laplace_meets_steady_heat_conduction_by_its_equation` `test:pca_and_pod_are_the_same_method_by_other_names_once_the_registry_relates_them` `test:without_the_relation_pca_and_pod_do_not_connect` `test:shared_references_give_a_shared_source_edge_and_unrelated_papers_none` `test:meaning_alone_gives_at_most_related` `test:an_equation_named_once_in_passing_connects_nothing` `test:edges_come_strongest_first_with_stable_ids` `test:a_common_method_that_is_each_papers_own_still_joins_them` `test:one_shared_topic_word_is_not_a_shared_method`
- What a link stands on (design §19): every edge carries `shared` (the equation with each paper's name and the steps between the forms, methods with each paper's own name, sources, terms, closest sections), made in `fuse.rs`; `core/src/seed.rs` is the built-in table of methods under other names and their relations (`Registry::add_seed`); `profile.rs` knows the names fields give one equation; `discover.rs` tells a walk's link by a method or equation before a phrase and never by a journal. Reader: `ui/reader/src/connections/Shared.tsx` (the list in the map's hover card, the link pane and the Connected panel); Discover has a link card and a Journals view (off by default).
- best: a link says what it stands on: one method under two names with each paper's name, one equation under two fields' names with the step between the forms, terms that are phrases — `test:one_method_under_two_names_links_with_no_pack_and_says_each_papers_name` `test:one_equation_under_two_fields_names_is_told_with_the_step_between_the_forms` `test:shared_terms_are_phrases_never_single_words_or_plain_talk` `test:profiling_the_library_finds_bem_and_steady_heat_on_one_equation`
- best: built-in names join one method and never two pack pages; equation names are read whole — `test:built_in_names_join_one_method_and_relate_its_special_cases` `test:built_in_names_do_not_join_two_pack_pages` `test:the_longest_equation_name_wins_and_plurals_read_as_one` `test:one_equation_named_by_two_fields_has_one_form` `test:equation_families_and_surnames_are_shown_as_a_reader_writes_them`
- best: a walk's link is about a method or an equation before a phrase, and never about a journal — `test:a_journals_name_is_never_what_links_two_works` `test:a_shared_method_or_equation_is_told_before_a_shared_phrase` `test:one_method_under_two_names_links_two_works`
- best: a model's line or sentence stays only on quotes that exist — `test:a_line_stays_only_when_its_quote_is_in_the_section` `test:partial_cards_reduce_to_one_with_alternatives` `test:long_sections_come_in_overlapping_windows` `test:the_prompt_names_every_field_and_the_schema_parses_as_text` `test:the_prompt_says_what_the_link_stands_on_and_numbers_the_quotes` `test:a_sentence_is_kept_only_when_it_rests_on_the_quotes_and_a_drop_says_why` `test:the_answer_is_written_before_it_is_judged`
- best: a cited source is kept only when it is the cited work and names the method — `test:a_source_is_kept_when_it_names_the_method_and_is_the_cited_work` `test:another_work_or_one_that_does_not_name_the_method_is_dropped`
- best: packs are installed only when they check, and removed whole — `test:the_library_installs_lists_reads_and_removes_packs` `test:the_library_refuses_a_changed_pack`
- best: through the bus with fake engines: the library is profiled offline, explanations are kept and not asked twice, sources only with the network — `test:profiling_the_library_finds_bem_and_steady_heat_on_one_equation` `test:an_explanation_is_kept_only_with_its_quotes_and_cards_drop_made_up_lines` `test:sources_are_read_only_with_the_network_and_kept_when_they_name_the_method` `test:a_folder_that_is_no_pack_is_refused_and_near_pages_need_a_profile`
- Window (E10): the Connected side panel (`ui/reader/src/connections/ConnectedPanel.tsx`: the papers it connects to with kind, strength and quotes, Explain, methods with their other names, sources and a method card, pack pages near it), Settings → Knowledge packs (`KnowledgePacks.tsx`). End-to-end `e2e/connections.mjs`.
- The library map (design §17, §17.5, founder request 2026-12-17): `connections.map` (`core/src/map.rs`: topic words of titles and openings by TF-IDF, meaning vectors as fallback, MDS into 3D and a force layout, a flat layout by stress majorisation (`place_flat`), fields cut at the best silhouette and named by what their papers present, shared methods and equations as marks; `facade/src/link.rs`). In the library under Ask the library, and in the selection bar: `ui/reader/src/connections/MapView.tsx` (flat by default: fit, pan, zoom at the pointer; topics as shapes with names; names that cover nothing; strongest links; 3D one click away; a pane with the topics, and for a paper, link, mark or topic what it connects to and why), the flat view's math in `view2d.ts` (tests `ui/reader/tests/connections-view2d.test.mjs`), the 3D view's in `scene.ts`.
- A map is made once: `facade/src/kept.rs` keeps the last four in memory and in the library's database with everything they were made from (`MadeFrom`); whatever writes a profile or a link goes through `Connections::changing`; a new rule of the map raises `MAP_VERSION`, a new thing it is made of goes into `MadeFrom` and gets a case in `each_change_makes_a_new_map`. What the channels need of a paper is worked out once (`Library::read` in `fuse.rs`).
- best: a map is read when nothing changed and made anew when anything did, and quicker ways give the same links — `test:a_second_opening_makes_nothing` `test:each_change_makes_a_new_map` `test:a_map_overtaken_by_a_change_is_not_kept` `test:another_library_has_its_own_map` `test:the_links_are_the_same` `test:the_quick_search_finds_the_same_names` `test:vectors_that_are_there_are_taken`
- best: the map places the same papers the same way, near in meaning near in space, fields of two or more named by what they share, marks with every use, only the papers asked — `test:the_same_papers_give_the_same_map_inside_the_unit_ball` `test:papers_of_one_topic_sit_nearer_than_papers_of_two` `test:a_field_needs_two_papers_and_is_named_by_what_they_share` `test:shared_methods_and_equations_are_marks_with_every_use` `test:only_the_papers_asked_and_the_edges_between_them` `test:the_map_has_only_the_papers_asked_and_says_which_are_not_profiled`
- best: a service names the groups of an open map once, from the papers' own words and none kept offline; the groups stay as they are — `test:a_service_names_the_groups_of_an_open_map_once` `test:nothing_of_a_paper_kept_offline_goes_into_the_name_of_a_group` `test:a_name_is_made_of_the_words_of_the_papers` `test:names_are_put_on_every_level_and_two_groups_never_get_one_name` `test:a_group_is_asked_about_once_with_the_papers_at_its_centre_and_the_names_beside_it`
- best: the 3D view turns, projects and picks the front-most thing under the pointer — `test:turning keeps a point's distance from the centre` `test:the centre is drawn in the middle, and nearer is bigger` `test:the camera stays within its limits` `test:the front-most dot under the pointer is picked` `test:far things are drawn first and fade` `test:a point's distance to a connection is measured to its nearest part`
- Discover from one paper (design §18, §18.8, founder request 2026-12-17): `connections.discover` reads the paper's own bibliography (`knowledge.references`, resolved), the comments on it, its corrections and retractions (`knowledge.notices`, always kept), its references (`knowledge.work_references`) and citing works (`knowledge.citing`) as many levels as chosen, embeds "title. abstract", keeps the 60 most alike to the paper, links each to its nearest in meaning, tells its kind (simulation, experimental, …), groups them as the map does and names the groups by the phrases their works share, and lays them out in 3D and flat (`core/src/discover.rs`, `facade/src/discover.rs`); the walk is kept, and brought up to date when read. In the Connected panel: `DiscoverView.tsx` (flat by default, groups as shapes, a short name per work, a pane with the groups, the works in the library and, for a work, its abstract and nearest; colour by kind, size by citation rank among neighbours, filters, short names in `discoverLook.ts`; what links them (`connections.discover_links`) and discover more from a work (`connections.discover_more`), design §18.9, tests `ui/reader/tests/connections-discover.test.mjs`).
- best: shared neighbours and meaning bring works together, the same walk gives the same places, groups are named by their titles, one work has one key — `test:shared_neighbours_pull_two_works_together` `test:close_in_meaning_is_close_in_space` `test:the_same_walk_gives_the_same_places_inside_the_ball` `test:groups_are_named_by_the_words_their_titles_share` `test:one_work_has_one_key_whatever_record_it_came_from` `test:the_most_alike_works_are_kept_and_linked_by_meaning` `test:the_kind_of_a_work_comes_from_its_words`
- Discover side by side and ahead (`docs/design/faster-map-2026-12-24.md` §7): `facade/src/gate.rs` lets four questions out at a time, one after a source asked to wait; `facade/src/ahead.rs` makes the walk Discover opens with, and what its links are about, before it is opened (`Walks`, `walk_ahead`, started by `prepare_ahead`); `DiscoverView.tsx` lists the works as they come and joins a walk that is being made. The suites make up slow sources with `e2e/lib/replay.mjs`.
- best: a walk goes as many levels as asked, takes the count per work, asks nothing with the network off or when kept, and marks the library's papers — `test:discover_walks_as_many_levels_as_asked_and_keeps_the_walk` `test:the_works_a_paper_cites_come_from_openalex`
- best: Discover draws size by a work's citation rank among its neighbours, one colour per kind, the paper never small, filters by phrase, years, citations, reach and library — `test:size is a work's rank among its neighbours, not a share of the most cited` `test:the paper itself is never drawn small` `test:every kind has its own colour and the legend lists the kinds present` `test:a filter keeps the works with a phrase chosen, in the years, cited enough, reached so, in the library`
- best: what links them and more from here (design §18.9): each link is named by the phrase both works use and few others do, and a walk from one work adds what it finds to the kept walk — `test:a_link_is_about_the_phrase_both_works_use_and_few_others_do` `test:phrases_that_run_into_each_other_are_told_as_one` `test:more_is_walked_from_one_work_and_added_and_every_link_says_what_it_is_about`
- After the evaluation of 3659b91 (design §20, founder request 2026-12-21): a pack page is a node only when it is a way of doing (`registry::method_page`) and a redirect joins it only when it names the page (`names::names_page`); a method most of the library names links no pair unless both say it is their own (`fuse.rs`: `own`, `common`); the kind and confidence follow every channel (`together`); the reference list is no text and no method; ligatures and loose accents a PDF lost are mended; paragraphs are cut by a word-piece budget and a refused one is embedded alone (`ProfileInfo.unembedded`); title, DOI and arXiv id from page one (`document` `metadata.rs`, `library.ts`), and Discover starts from them; an explanation says why it was dropped (`Edge.explanation_dropped`) and is given what the link stands on; a card is made from the section of the paper's own method; the local model names the paper's own methods with quotes checked word for word (`core/src/own.rs`); the map's fields are made from words and meaning and pulled by strong links; Discover reads a library paper's kind from its opening, asks the sources' whole reference list when the paper's own read short, and finds a preprint in OpenAlex by its arXiv DOI; a summary's number counts only next to the name it is given for (Knowledge `check.rs`).
- best: only a way of doing is a node, and only its real names join it; letters a PDF cut apart are no name and a word cut by a lost ligature or a loose accent is whole — `test:only_pages_of_a_way_of_doing_are_nodes_and_only_real_names_join_them` `test:a_redirect_names_a_page_only_by_its_words_or_its_initials` `test:a_symbol_is_kept_and_letters_cut_apart_are_no_name` `test:a_word_cut_by_a_lost_ligature_is_whole` `test:a_loose_accent_or_an_unmapped_glyph_does_not_cut_a_word`
- best: a common method links no pair by itself, one name is one method, and one weak channel reads weak — `test:a_method_most_of_the_library_says_links_no_pair_by_itself` `test:inflected_names_are_one_name_and_two_names_are_two` `test:one_weak_channel_reads_weak_and_agreeing_channels_add_up` `test:a_paragraph_of_plot_numbers_tells_nothing` `test:a_name_on_the_map_is_the_name_without_its_bracket`
- best: the reference list is not read as the paper's words, the equations the evaluation missed are named, a paragraph of symbols is cut shorter — `test:a_bibliography_reads_as_one_and_a_citing_paragraph_does_not` `test:a_journal_in_the_reference_list_is_no_method` `test:a_method_is_quoted_from_the_text_not_from_the_title_and_authors` `test:a_name_that_goes_on_past_its_head_is_not_cut_there` `test:the_papers_own_method_leads_its_list_however_the_list_writes_it` `test:the_equations_the_evaluation_missed_are_named` `test:a_paragraph_of_symbols_is_cut_shorter_than_one_of_words`
- best: the paper's own methods by the model are kept only on its own words — `test:the_prompt_gives_the_abstract_then_the_method_part` `test:a_method_is_taken_only_with_its_name_in_a_quote_of_the_paper`
- best: a method joins two papers when both use it, not when one names it; what the digest read of the methods is taken without a question — `test:a_method_joins_two_papers_only_when_both_use_it` `test:what_a_model_read_settles_what_the_words_leave_open` `test:what_the_digest_read_of_the_methods_is_taken_without_a_question` `test:summaries_are_checked_against_their_section`
- best: the whole library is read, however large; making the edges again keeps the model's own methods and what it refused — `test:a_library_larger_than_one_page_of_papers_is_profiled_whole` `test:learning_the_names_again_keeps_the_methods_the_paper_calls_its_own` `test:a_reason_the_model_refuses_twice_leaves_the_link_and_stays_away`
- best: a name stands in a text in singular or plural, and one work, id or embedding model has one key in every spelling — `test:a_name_in_the_plural_inside_a_quote_is_still_its_name` `test:a_source_that_names_the_method_in_the_plural_names_it` `test:old_arxiv_ids_and_every_doi_address_give_one_key_each` `test:old_arxiv_ids_are_different_works_and_one_doi_is_one` `test:one_embedding_model_is_one_whatever_its_path`
- best: a model's answer is kept for the models it was asked of — `test:an_answer_of_another_model_is_asked_again`
- best: a model is asked through Inference's client with the engine's versioned prompts, and its text goes no further than the papers allow; a quote stands whatever print did to it — `test:a_model_request_goes_no_further_than_the_papers_allow` `test:every_prompt_asked_for_is_there_with_the_room_of_its_answer` `test:what_print_does_to_a_quote_does_not_matter_but_a_short_one_proves_nothing`
- best: page one gives the title and the arXiv id, and a summary's number is checked next to its name — `test:the_arxiv_stamp_gives_the_id_without_its_version` `test:the_title_is_the_largest_lines_of_the_top_of_page_one` `test:a_template_sentence_is_no_title` `test:a_number_given_for_another_name_is_wrong`
check: `cargo test -p ep-connections-core -p ep-connections-adapter-store -p ep-connections-adapter-pack -p ep-connections` · `cargo xtask arch-check` · `cargo xtask eval connections` · `cargo xtask wiki-pack sample` · `node e2e/connections.mjs` · `node e2e/connections-fixtures.mjs` (measures the fixture papers for `eval connections`)

## #shared What every engine uses and nobody writes again
tags: squash, sentences, numbers, quote, evidence, doi, arxiv, prompt, prompts.toml, model, ask, link, task, testkit, copy, shared
connects: #bus #inference #chat #harness
practice: engine ai test
- `foundation/text` (`ep-text`, pure, cores may use it): white space, head and tail, folding, sentences, numbers (powers of ten and Persian digits included), common chemical formulas in one spelling (`formulas`: "CO₂", "CO 2"), what a text says an abbreviation stands for (`abbreviations`), DOIs and arXiv ids in one spelling, whether a quote stands in a text (`quote`), and numbered evidence within a budget (`evidence`). Places are ranges of bytes.
- `ep_bus::Link` is an engine's way to the others: a nested call keeps who asked and ends with the call it is made in. `ep_bus::Task` ends with its owner.
- `engines/inference/client` (`ep-inference-client`) is the only way to a language model: `Model` (`text`, `json`, `corrected`, `tokens`, and the mark of how far a text may go) and `Ask`. It is of `Role::Client`: only facades of engines that may use Inference depend on it.
- What a model is told is in the engine's `facade/assets/prompts.toml`, each prompt with a version; provenance records `name@version`.
- A check of what a model said is written once: code finds what is wrong, the model is asked once to correct it (`Model::corrected`), and what is still wrong is taken out. Statements about a table (`ep_text::tables`: every number in the row and column it is said of) go this way in chat answers and in explanations of tables.
- `testkit` (`ep-testkit`): the repository root, fixtures and PDFium for tests. A missing file skips the test and says so; with `EP_TEST_REQUIRE` set (Linux CI) it fails. Until 2026-12-22 every PDF test was skipped on Linux without a word, because it looked for PDFium in the Windows folder.
- Not one, on purpose: the LaTeX readers of Connections (normal forms) and Understanding (symbols), the citation styles, the search's own folding (it keeps places).
- best: a second copy is found by a tool; one that differs on purpose says why (`// own copy: …`) — `test:there_are_no_second_copies` `test:a_second_copy_is_found_under_any_name_and_layout`
- best: a nested call ends with the outer one and keeps who asked — `test:a_nested_call_ends_with_the_outer_one` `test:a_nested_call_keeps_who_asked`
- best: only what a model was shown can be cited — `test:only_what_was_shown_can_be_cited` `test:what_was_asked_for_is_shown_when_not_all_fits`
- best: one correction, kept only when it is better — `test:an_answer_is_corrected_once_and_the_better_one_stands`
- best: a quote keeps signs and decimal points — `test:what_changes_the_meaning_does` `test:powers_of_ten_are_part_of_the_number`
- best: every prompt asked for is in the asset, and no other — `test:every_prompt_asked_for_is_there` `test:every_question_has_its_prompt`
- best: what is said of a table agrees with its cells, whoever says it — `test:what_is_said_of_a_table_agrees_with_its_cells` `test:an_answer_about_a_table_agrees_with_its_cells`
- best: a unit after a number ends a sentence, an initial does not — `test:a_unit_ends_a_sentence_and_an_initial_does_not`
- best: a contract's document and its code name one version — `test:a_version_is_read_from_a_document_and_from_code` `test:there_are_no_second_copies`
check: `cargo xtask arch-check` · `cargo test -p ep-text -p ep-bus -p ep-inference-client`

## #harness One harness of the suites, one list of checks
tags: e2e, suite, harness, check, release, ci, budgets, perf, chromium, page driver
connects: #commands #golden #viewer
practice: test release
- `e2e/lib.mjs` `suite(name, run)` owns the arguments, clean folders, port, app, checks, pictures, report and exit code; the page driver is `e2e/lib/page.mjs` (keys, real clicks, theme, text selection), the start of the app `e2e/lib/app.mjs`. A tool in `e2e/` that is not a suite (`connections-fixtures.mjs`) calls no `suite(` and is run by nobody else.
- `cargo xtask check` (`xtask/src/checks.rs`) is the list of checks; `cargo xtask release` runs it, then the app, every suite and the installer. Quality figures are `cargo xtask eval` (#golden).
- The harness is tested without the app, on a stand-in one (the computer's Chromium, `EP_CHROMIUM`): `node --test e2e/tests/*.test.mjs`. On Windows those tests are skipped; the Linux CI runs them.
- best: a failed check, a thrown error, an exception of the page or a run without a check fails the suite, and the app is closed in every case — `test:a_passing_suite_exits_zero_and_closes_the_app` `test:a_failed_check_fails_the_run` `test:a_thrown_error_fails_the_run_and_closes_the_app` `test:an_error_outside_the_flow_fails_the_run` `test:an_uncaught_exception_of_the_page_fails_the_run` `test:a_run_without_a_check_fails` `test:an_app_that_does_not_start_fails_the_run`
- best: a part that fails leaves the next to run, and a check that failed once stays failed — `test:a_failing_phase_leaves_the_next_one_to_run` `test:a_check_that_failed_once_stays_failed`
- best: only a file that calls `suite(` is run as a suite — `test:a_tool_in_e2e_is_not_a_suite` `test:a_release_runs_no_tool_as_a_suite_and_the_app_of_this_computer`
- best: a check must be able to fail: a measurement that failed is over budget, page code keeps its backslashes, a tool gives the quotes there are — `test:a_measurement_that_failed_is_over_budget` `test:no_pattern_loses_its_backslash_in_page_code` `test:a_newline_is_looked_for_as_a_newline` `test:the_fixtures_tool_carries_the_quotes_of_the_methods`
- `e2e/controls.mjs` presses what the other suites leave out: a library of hundreds of papers, the matrix's copy and page chip, a server and a page model taken away, a section in *Contents*, Discover at its largest.
- `e2e/speed.mjs` times the steps of a person on made-up papers (`e2e/lib/papers.mjs`) and counts the commands each one asks (`e2e/lib/calls.mjs`); `SPEED` in `e2e/lib/budgets.mjs` holds its budgets. Suites that need a model but not its wisdom use the stand-in one (`e2e/lib/model.mjs`), which can use up its room with thinking.
- best: a step that was not measured is too slow, and the stand-ins do what they say — `test:a_step_that_was_not_measured_is_too_slow` `test:the_stand_in_model_uses_up_its_room_with_thinking` `test:a_made_up_paper_is_the_same_every_time`
- best: CI runs every check of the list — `test:ci_runs_every_check_of_the_list` `test:every_check_runs_and_the_failed_ones_are_named`
check: `cargo xtask check --fast` · `cargo test -p xtask` · `node --test e2e/tests/*.test.mjs` · `node e2e/speed.mjs <reader.exe> <scratch> <out>` · `node e2e/controls.mjs <reader.exe> <scratch> <out>`

## #pitfalls Things that cost time
tags: pitfall, bug, lesson, gotcha
connects: #start #commands
practice: bug test
- A lock guard inside an `if let` condition lives through the block: clone first, then await. Two `.lock()` of one lock in one statement wait for each other forever.
- Python heredocs turn `\r\n` into real line breaks in Rust byte strings.
- `ref` on an SVG child is not bound in Solid; find it by id. Compare zoom by value, not by object.
- Timings measured while compiling, or while other programs use the CPU, are not results.
- A dry run may skip a step only if that step is checked elsewhere on the real path (the print failure).
- best: a lesson becomes a test where it can — `test:chunked_body_split_anywhere`
check: `cargo test -p xtask`
