# Fixing all the problems: rules, test cases and phases

Date: 2026-12-25 · Status: **in the app and checked on GitHub runners; goals 15 and 24 are reached on the laptop**, see phase 8 (state of each problem: §1) · Problems 1–7:
`docs/design/faster-map-2026-12-24.md` · Problems 8–37 with causes:
`docs/design/app-audit-2026-12-25.md`

For each problem: the **rule** that would have prevented it, what to **do**, and the **tests** that show
it is gone and keep it away. The phases say what comes first and when a phase is finished.

## 1. The phases

| Phase | What a person gets | Problems | Needs |
|---|---|---|---|
| 0 | Nothing yet: the ground to measure on | – | – |
| 1 | Nothing is broken any more; the library answers at once | passed on the built app (2026-12-25); same links as before in the golden test |
| 2 | Right and complete answers, right citations | passed on the built app (2026-12-25) |
| 3 | A quick start, and sources that do not refuse | done, checked below the app; the speed goal is met only for short texts |
| 4 | Nothing is worked out twice | done, checked below the app |
| 5 | The map opens at once | passed on the built app (2026-12-25) |
| 6 | Discover shows works in seconds, then is ready ahead | passed on the built app (2026-12-25) |
| 7 | Smooth reading and quicker library answers | done, checked below the app; a walk made ahead was not watched with real sources |
| 8 | A release that was tried as a whole | passed on the built app (2026-12-25) |

Phases 1, 2, 3 and 4 do not wait for each other. If they are done side by side, look out for files two
of them change: `App.tsx` (3, 4), `library.ts` (1, 2, 4), the chat (1, 2).

### The state of each problem (2026-12-25)

"Checked below the app" means: by the tests of the engines and of the interface, not in the window. The window was
driven on Windows, macOS and Linux runners (Linux last: 85 checks, run 51810863045).
38–40 were found while the others were fixed.

| # | Problem | State |
|---|---|---|
| 1 | The map does the same work again | passed on the built app (2026-12-25); same links as before in the golden test |
| 2 | The finished map is thrown away | passed on the built app (2026-12-25) |
| 3 | Texts are embedded one at a time | done, checked below the app; the speed goal is met only for short texts |
| 4 | The same text is embedded twice | done, checked below the app |
| 5 | Removed papers are on the map | passed on the built app (2026-12-25) |
| 6 | An empty window while the map is made | passed on the built app (2026-12-25) |
| 7 | Discover starts only when it is asked | done, checked below the app; not watched with real sources |
| 8 | The chat over the whole library fails | passed on the built app (2026-12-25); the check of a chat over several papers failed in one of two runs (no answer within 15 s), cause not found |
| 9 | *Understanding* misses answers | done, goal reached with the real Qwen3-4B (2026-12-25): 17 of 19 right and 5 of 5 refusals right, the same as *Facts*; it was 16 of 19 and 4 of 5 for both. Two are still missed: the neurons of the Y-shaped mixer, and of the hidden layers relative to each other |
| 10 | AI buttons that give nothing | passed on the built app (2026-12-25) with a stand-in model; with a real API model on the installed app *Suggest* gave a text three times of three, and *Explain* explained the table twice of two |
| 11 | References are looked up again and again | passed on the built app (2026-12-25) |
| 12 | The setup switches online sources off | passed on the built app (2026-12-25) |
| 13 | Citations without authors and year | passed on the built app (2026-12-25) |
| 14 | The window waits for the page models | passed on the built app (2026-12-25): 0.6 s to the library on a GitHub runner |
| 15 | Discover asks one at a time | passed on the built app (2026-12-25): first work after 2.4 s (goal 5 s), all after 54 s (goal 60 s; it was 261 s, then 69 s), with recorded sources |
| 16 | Checking links takes minutes | done, checked below the app; whether links are as right as before is not compared with a real model |
| 17 | The Connected panel searches anew | passed on the built app (2026-12-25) |
| 18 | Clicks in the library wait | passed on the built app (2026-12-25): 13 ms on a GitHub runner (goal 80 ms) |
| 19 | The library is read again after each change | passed on the built app (2026-12-25); a paper brought back did not follow its changes, corrected after the run |
| 20 | Summaries are read again at each step | done, checked below the app |
| 21 | Page text and citation marks are read again | done, checked below the app |
| 22 | A matrix is not kept | passed on the built app (2026-12-25) |
| 23 | A question to the library does its steps in a row | passed on the built app (2026-12-25); words that stick together: no cause found |
| 24 | Scrolling drops frames | reached on the laptop: 24 measurements without a stop over 100 ms, the first page in at most 0.66 s, slow frames at most 0.4 % (second round, below). On a GitHub runner without a graphics card measured only before that round: one stop (177 ms) and the first page after 1.02–1.05 s in 4 of 24 |
| 25 | Changing the layout takes a second | passed on the built app (2026-12-25): 0.15 s; the page in view is drawn first |
| 26 | Marks are read twice | passed on the built app (2026-12-25) |
| 27 | The Zotero sheet shows nothing | passed on the built app (2026-12-25) |
| 28 | Calls that are not needed | passed on the built app (2026-12-25) |
| 29 | Escape and Tab stop working in a dialog | passed on the built app (2026-12-25) |
| 30 | Copy says nothing | passed on the built app (2026-12-25) |
| 31 | The second half of a question is dropped | done, checked below the app; with the real Qwen3-4B both halves are answered in 5 of 6 two-part questions; with a real API model one question had one half answered and the other named as not answered, though a table has it |
| 32 | The explanation of a table does not see its cells | done, checked below the app |
| 33 | Wrong or unclear texts | passed on the built app (2026-12-25) |
| 34 | "arXiv:1706.03762" is refused | done, checked below the app |
| 35 | Controls without a name | passed on the built app (2026-12-25) |
| 36 | A rename cannot be undone | passed on the built app (2026-12-25) |
| 37 | Persian digits stay in the English text | done, checked below the app |
| 38 | AI buttons are off when only a server is set up | done, checked below the app |
| 39 | Keys reach the library behind a dialog | passed on the built app (2026-12-25) |
| 40 | Text selected after a scroll copies nothing | a fault of the check, not of the app: the text is copied right (Windows and macOS) |

### How each fix is made

1. A branch from `develop`: `fix/<name>`, one problem or one pair that shares a cause.
2. Write the test first and **see it fail** on the version with the bug.
3. When a command or an event changes: its `CONTRACT.md` first, then `cargo xtask gen`, then code.
4. Fix it. Look for the same mistake elsewhere and fix that too.
5. Put the rule into its recipe in `docs/best-practices.md` with the test as `proof`, **in the same commit**.
   Not earlier: `cargo xtask practices` refuses a proof that does not exist.
6. `cargo xtask check`, and the end-to-end suite named with the test.
7. Write the new number beside the old one in §4 and set the state of the problem.

### Rules for all the tests

- **Count calls, not time, wherever possible.** "The second opening asks nothing" is the same on every
  computer and can run in CI. Times are taken only by the end-to-end suites, on a quiet computer: three
  runs, the middle one counts.
- No test needs the network, a real key or a private paper: stand-in servers, recorded replies
  (`EP_SCHOLAR_REPLAY`), `EP_KEYSTORE=memory`, and the papers of `cargo xtask fetch-fixtures`.
- Real clicks and keys, on the built app. First check that the step happened, then its result.
- The level of each test: **unit** (`ui/*/tests`, `core`), **engine** (`engines/*/facade/tests`, on the bus with
  fakes), **e2e** (`e2e/*.mjs`), **golden** (a real model, by hand, not in CI).

## 2. The rules, by recipe

These are the lines to add to `docs/best-practices.md`, each together with its fix.

| Recipe | Rule | Problems |
|---|---|---|
| data | A list of papers is always the papers **in the library**; what is kept of removed ones never leaves the engine | 5, 8 |
| data | What costs more than 100 ms is kept with everything it was made from in its key; each of these has a test that makes it anew | 2, 17, 21, 22 |
| data | An event says **what** changed; a listener renews that and nothing else | 19, 20, 26 |
| longwork | Requests that do not need each other go side by side, within a limit; the first result is shown at once | 3, 15, 16, 23 |
| longwork | The same input is worked out once: vectors, page text, paragraphs | 1, 4, 21 |
| longwork | What failed is remembered with its time; 429 and `Retry-After` are followed and said | 11 |
| page | Say within 100 ms that something is being made; a slow part never holds back the quick ones | 6, 17, 27 |
| page | Only typed text waits before it searches; a click never does | 18 |
| page | Nothing that can load later stands before the window | 14, 28 |
| dialog | Esc and Tab work wherever the focus is, also when the focused button goes away | 29 |
| setting | A setting is written only when the person changed it, never from a value that has not loaded | 12 |
| popup | Every action says that it worked or why not; an empty `catch` is not allowed | 30 |
| ai | A model that thinks needs room for it; an empty or cut answer is tried again and then said, never shown | 10 |
| ai | Passages before summaries; the room goes by the model; a refusal is never "supported" | 9 |
| ai | Each part of a question gets an answer or "not in the paper" | 31 |
| ai | What code can read or change (cells, digits) is not left to the model | 32, 37 |
| fact | Details of a paper come from the best source there is, and say which one | 13 |
| longwork | Work that starts by itself needs permission, goes on where it stopped, and gives way to the person | 7 |
| longwork | Record before changing: a slow spot is named by a measurement, then fixed | 24 |
| page | The page in view first and sharp; its neighbours after | 25 |
| page | One word for one thing; a text about the machine is made from what is really used; every control has a name | 33, 35 |
| data | Every change in the library can be undone in place | 36 |
| command | Take every usual way of writing something; ask for state by event, not by timer | 28, 34 |

## 3. Each problem

### Phase 0: the ground

- **Measure 0.2.1 first.** The audit was made on 0.2.0. Repeat the numbers of §4 on 0.2.1 and strike out what
  is gone.
- **A suite for speed, `e2e/speed.mjs` (new):** start, map, Connected, library clicks, matrix, zoom and
  scrolling on a made-up library of 20 and of 150 papers. It becomes part of `cargo xtask release` like every
  suite. It writes times **and the number of calls** of
  each step, and judges them by `e2e/lib/budgets.mjs`.
- **A stand-in model that thinks:** `e2e/chat.mjs` already has a stand-in server. Give it a mode that uses up 200
  tokens before its first word and ends with `finish_reason: "length"` when there were fewer.
- **A set of questions that may be public:** 24 questions about the fixture papers, 19 with an answer and 5
  without, in the form of `docs/accuracy.md`. The questions of the audit are about private papers and cannot
  be put here.
- **The log** gets, for each model call: finish reason, tokens written, and whether the text was empty.
- **Finished when:** all numbers of §4 are there for 0.2.1, and the suite gives the same verdict three times in
  a row.

### Phase 1: nothing broken

#### 8. The chat over the whole library fails

- **Rule:** a list of papers is always the papers in the library. One missing paper never ends an answer.
- **Do:** give the scope "library" the list of its papers in `scope_papers`; in `chat.rs:806` leave out a paper
  that is missing. Look for the same `?` in the other uses of `self.item`.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_removed_paper_is_not_found_by_search` | engine, `knowledge/facade/tests/passages.rs` | Two papers indexed, one removed; search its own words → no passage of it |
| `the_library_chat_goes_on_without_a_removed_paper` | engine, `knowledge/facade/tests/chat.rs` | The same; ask the whole library → an answer from the other paper, no error |
| `a_restored_paper_is_found_again` | engine, `knowledge/facade/tests/passages.rs` | Restore it; search → found, and nothing was indexed anew |
| `asking_the_library_after_removing_a_paper` | e2e, `e2e/chat.mjs` | Remove a paper with the menu, choose *The whole library*, ask → an answer with a source |

#### 5. Removed papers are on the map

- **Rule:** the same as 8. Write one helper for both, so that a third place cannot get it wrong.
- **Do:** `library_map` takes only papers of the library; check `connections.graph` and `related` too. Keep the profile.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_removed_paper_is_not_on_the_map` | engine, `connections/facade/tests/pipeline.rs` | Three profiles, one paper removed → two papers on the map |
| `related_and_graph_leave_out_removed_papers` | engine, same file | The same for both commands |
| `a_restored_paper_is_on_the_map_at_once` | engine, same file | Restore it → three papers, no profile made anew |
| `no_paper_on_the_map_is_named_by_an_id` | e2e, `e2e/connections.mjs` | Remove a paper, open the map → every name is a title |

#### 12. The setup switches online sources off

- **Rule:** a setting is written only when the person changed it.
- **Do:** wait for `network()` before the page is shown; keep the choice as "not touched" until the switch is used.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_setup_keeps_what_was_not_touched` | e2e, `e2e/layout.mjs` | Sources on; press *Next* through all pages → still on |
| `the_setup_writes_what_was_chosen` | e2e, same file | Switch it off, then on in a second run → each choice is kept |
| `a_slow_setting_is_not_overwritten` | unit, `ui/reader/tests` (new `setup.test.mjs`) | The setting loads after *Next* was pressed → nothing is written |

#### 18. Clicks in the library wait

- **Rule:** only typed text waits.
- **Do:** `setFilter` waits 150 ms only when `text` changed; an answer to an older filter is thrown away.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_click_does_not_wait` | unit, `ui/reader/tests` (new `library-filter.test.mjs`) | Choose a folder → the list is asked for in the same turn |
| `typing_asks_once` | unit, same file | Five letters within 100 ms → one request |
| `an_older_answer_does_not_replace_a_newer_one` | unit, same file | Two filters, the first answers last → the list of the second |
| `library_clicks` | e2e, `e2e/speed.mjs` | Folder, tag, sort → list settled in **under 80 ms** |

#### 29. Escape and Tab stop working in a dialog

- **Rule:** a dialog keeps the keys as long as it is open.
- **Do:** in the kit's `Dialog`: when the focus falls out of the top dialog, give it back to its box.

| Test | Level and place | Given, when, then |
|---|---|---|
| `esc_closes_after_the_focused_button_went_away` | e2e, `e2e/layout.mjs` | The focused button goes away, then Esc → closed |
| `tab_stays_in_the_dialog` | e2e, same file | The same, then Tab 20 times → the focus is always inside |
| `esc_closes_only_the_top_dialog` | e2e, same file | A question over a dialog, Esc → only the question closes |

#### 30. Copy says nothing

- **Rule:** every action says that it worked or why not.
- **Do:** one helper `copyText` for all places, with "Copied" and "Could not copy". Let `ui/kit/scripts` refuse a
  direct `clipboard.writeText` elsewhere.

| Test | Level and place | Given, when, then |
|---|---|---|
| `copying_text_says_so` | e2e, `e2e/selection.mjs` | *Copy* and *Copy with the citation* → "Copied", and the clipboard holds the text |
| `a_failed_copy_is_said` | unit, `ui/reader/tests` (new `copy.test.mjs`) | The clipboard refuses → "Could not copy" |

#### 34. "arXiv:1706.03762" is refused

- **Rule:** take every usual way of writing something.
- **Do:** in `ui/reader/src/shell/from-web.ts` turn arXiv numbers into their DOI (`10.48550/arXiv.…`). They then go the
  way of a DOI, which also brings authors and year.

| Test | Level and place | Given, when, then |
|---|---|---|
| `every_way_to_write_an_arxiv_number` | unit, `ui/reader/tests/from-web.test.mjs` | `arXiv:1706.03762`, `1706.03762v5`, `hep-th/9901001`, the abs and pdf addresses → the same kind of DOI |
| `a_number_that_is_none_is_refused` | unit, same file | `1706`, `12345.6` → the clear message of today |

#### 33. Wrong or unclear texts

- **Rule:** one word for one thing; a text about the machine is made from what is really used.
- **Do:** the seven texts of the audit (§7). Repair broken signs when details are saved, in one helper of `ep-text`.

| Test | Level and place | Given, when, then |
|---|---|---|
| `one_word_for_a_folder` | unit, `ui/kit/tests` (new `words.test.mjs`) | No text of the string table says "collection" to a person |
| `texts_name_the_model_in_use` | e2e, `e2e/models.mjs` | "API only" → no "local model", no warning about small models |
| `broken_signs_are_repaired` | unit, `ep-text` | `â€™` → `’`, `&amp;` → `&`; right text, with é and Persian, stays as it is |
| `a_model_is_listed_once` | engine, `inference/facade/tests/models.rs` | The same file in two folders → one line |

#### 35. Controls without a name

- **Rule:** every control has a name, also lists and switches.
- **Do:** name them on the *Language model* page; widen the check of `e2e/screens.mjs` to `select` and `input`.

| Test | Level and place | Given, when, then |
|---|---|---|
| `every_control_has_a_name` | e2e, `e2e/screens.mjs` | Every screen and every settings page → no control without a name |

#### 36. A rename cannot be undone

- **Rule:** undo in place of asking, for every change in the library.
- **Do:** use the undo slot that removing a paper already uses.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_rename_is_undone_with_ctrl_z` | e2e, `e2e/library.mjs` | Rename, Ctrl+Z → the old title; Ctrl+Z again → nothing more |
| `ctrl_z_in_a_field_stays_in_the_field` | e2e, same file | Ctrl+Z while typing → only the typed text changes |

#### 38. AI buttons are off when only a server is set up

- **Cause:** `canExplain` asked for a chat model and a program on this computer, whatever kind of work it was for, so a
  matrix said "No language model was found" while a server answered the chat.
- **Rule:** whether a button works is decided by the same rule that later chooses the model.
- **Do:** `canAnswer(kind, models)` in `where-models.ts`; every button asks for its own kind of work.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_server_alone_answers_everything` | unit, `ui/reader/tests/where-models.test.mjs` | Only a server → every kind of work is on |
| `in_hybrid_each_kind_goes_its_own_way` | unit, same file | Hybrid without a local model → on only where a server is chosen |
| `pictures_are_looked_at_on_this_computer` | unit, same file | Only a server → looking at a picture stays off |

#### 39. Keys reach the library behind a dialog

- **Cause:** the library looked only at where the focus is. With a dialog open and the focus on nothing, *Delete*
  removed the chosen papers behind it.
- **Rule:** while a dialog is open, no key acts on what is behind it.
- **Do:** the kit says whether a dialog is open (`dialogOpen`); the library's keys do nothing then.

| Test | Level and place | Given, when, then |
|---|---|---|
| `keys_do_nothing_behind_a_dialog` | e2e, `e2e/library.mjs` | Two papers chosen, a dialog open, Delete → both are there and still chosen |

**Phase 1 is finished when** all these tests pass, and by hand: remove a paper, ask the library, open the map.

### Phase 2: right answers

#### 10. AI buttons that give nothing

- **Rule:** a model that thinks needs room for it. An empty or cut answer is never shown as an answer.
- **Do:** first **prove the cause** with the finish reason from phase 0. Then: a least number of tokens for every
  answer of a server model, not only structured ones; one more try with more room when it was cut and empty;
  the beginning that the app puts before an answer ("Table 3 gives") is not an answer by itself. The chat
  (600 tokens) goes the same way: check it too.
- **If the cause is another one:** stop here and write it down; the tests stay the same.

| Test | Level and place | Given, when, then |
|---|---|---|
| `thinking_does_not_eat_the_answer` | engine, `inference/adapters/remote/tests/remote.rs` | A server that thinks for 200 tokens, a limit of 80 → a text |
| `an_empty_cut_answer_is_tried_once_more` | engine, `inference/facade/tests/servers.rs` | First empty and cut, then a text → that text, two calls |
| `an_answer_that_stays_empty_is_an_error` | engine, same file | Always empty → a typed error, two calls and no more |
| `a_beginning_alone_is_no_explanation` | engine, `understanding/facade/tests/objects.rs` | Nothing after the beginning → an error, not "Table 3 gives" |
| `suggest_gives_a_sentence` | e2e, `e2e/notes.mjs` | The stand-in that thinks; *Suggest* → a suggestion, and Tab keeps it |
| `a_local_answer_keeps_its_length` | engine, `inference/facade/tests/order.rs` | A local model → the limit of today, so it does not get slower |

#### 9. *Understanding* misses answers

- **Rule:** passages before summaries; the room goes by the model; a refusal is never "supported".
- **Do:** the five steps of the audit (§5). One at a time, with the questions asked after each: otherwise nobody
  knows which one helped.

| Test | Level and place | Given, when, then |
|---|---|---|
| `passages_are_not_pushed_out_by_the_summary` | engine, `knowledge/facade/tests/chat.rs` | A summary of 6000 characters and a passage with the number → the passage is in what the model gets |
| `the_room_goes_by_the_model` | unit, `knowledge/core` | A context of 4,000 and of 128,000 tokens → small and large room, never over the context |
| `a_refusal_is_never_supported` | unit, `knowledge/core` | "The provided passages do not state…", "do not specify" → a refusal. "The authors do not state a limit, but use 5" → none |
| `passages_alone_before_giving_up` | engine, `knowledge/facade/tests/chat.rs` | First a refusal → one more try with passages only, then the answer |
| `a_search_is_not_made_twice` | engine, same file | The same words again → no second search |
| `understanding_is_as_right_as_facts` | golden, `knowledge/facade/tests/golden_chat.rs` | The 24 questions, three times → as many right as *Facts* or one fewer; all 5 without an answer refused |

- Ask the local model of `docs/accuracy.md` too (Qwen3 4B with e5-small-v2). Its numbers must not get worse.

#### 13. Citations without authors and year

- **Rule:** details come from the best source there is, and say which one.
- **Do:** a paper with a DOI is looked up once when sources are allowed, also when it came by an address or as a
  file. What the person typed is never overwritten. Papers already there are done slowly in the background.
  Year and journal need a place in the workspace: contract and migration first.

| Test | Level and place | Given, when, then |
|---|---|---|
| `an_address_brings_authors_and_year` | e2e, `e2e/references.mjs` | The arXiv address, recorded replies → authors and year in the cite sheet |
| `all_styles_have_authors_and_year` | engine, `publishing/facade/tests/cite.rs` | That paper → no "n.d." in the seven styles and BibTeX |
| `what_a_person_typed_stays` | engine, `workspace/facade/tests/library.rs` | A title from the user, then details from a source → the title stays, authors are added |
| `nothing_is_asked_when_sources_are_off` | engine, `knowledge/facade/tests/airgap.rs` | Sources off, or a paper kept offline → no request |
| `a_name_is_not_a_title` | engine, `document/facade/tests/metadata.rs` | The PDF's title field holds a person's name, page one a title → the title of page one |

#### 31. The second half of a question is dropped

- **Rule:** each part of a question gets an answer or "not in the paper".
- **Do:** first find out where the half is lost: in the search or in the answer (look at the passages found). Then
  search for each part, and check at the end that each has an answer.

| Test | Level and place | Given, when, then |
|---|---|---|
| `both_halves_are_searched` | engine, `knowledge/facade/tests/chat.rs` | "What are the limits, and how were the cases chosen?" → passages for both |
| `a_missing_half_is_said` | engine, same file | Only one half is in the paper → its answer, and "not in the paper" for the other |
| `one_question_stays_one` | unit, `knowledge/core` | "The effect of heat and pressure on yield" → not split |
| `two_part_questions` | golden, `golden_chat.rs` | Six such questions → both halves in at least five |

#### 32. The explanation of a table does not see its cells

- **Rule:** what code can read is given to the model; when it could not be read, that is said.
- **Do:** the same reading as *Open as table*; else the words inside the table; and log which one was used.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_cells_are_what_open_as_table_shows` | engine, `understanding/facade/tests/objects.rs` | Every table of the fixtures → the cells given are those of `document.table` |
| `a_table_that_cannot_be_read_gives_its_words` | engine, same file | No cells → the words inside it are given |
| `explained_numbers_stand_in_the_table` | e2e, `e2e/objects.mjs` | Explain a table → every number in the text is in a cell |

#### 37. Persian digits stay in the English text

- **Rule:** what code can change is not left to the model.
- **Do:** after the translation change Persian and Arabic digits and the decimal sign by code; compare the numbers of
  both texts. Give the model the title of the paper, so that a word with two meanings gets the right one.

| Test | Level and place | Given, when, then |
|---|---|---|
| `digits_become_latin` | engine, `understanding/facade/tests/translate.rs` | ۰٫۵ → 0.5, ۱۲۳ → 123, ٤٫٢ → 4.2 |
| `no_number_is_lost` | engine, same file | A text with six numbers → the same six in the translation, else "check the numbers" |

**Phase 2 is finished when** the 24 questions, six two-part questions and all tables of the fixtures were run before
and after, and both results stand in `docs/accuracy.md`.

### Phase 3: start and network

#### 14. The window waits for the page models

- **Rule:** nothing that can load later stands before the window.
- **Do:** make the window, then load each model in the background or when a page first needs it. A page that comes
  first waits for its model and does not go on without it.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_window_does_not_wait_for_models` | engine, `document/facade/tests/intel.rs` | Models that take 5 s to load → a paper opens and shows its text meanwhile |
| `the_first_page_waits_for_its_model` | engine, same file | Ask for a page's objects at once → the same result as with a loaded model |
| `a_model_is_loaded_once` | engine, same file | Four pages at the same time → one load |
| `a_broken_model_does_not_stop_the_start` | engine, same file | A damaged file → the app runs, and the settings say what is wrong |
| `start` | e2e, `e2e/speed.mjs` | Models installed → library seen in **under 1.5 s**, no more than 0.3 s over an empty data folder |

#### 11. References are looked up again and again

- **Rule:** what failed is remembered with its time; a source that asks to wait gets its wait.
- **Do:** as in the audit (§5). The effect takes the id through `createMemo`.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_same_paper_is_looked_up_once` | unit, `ui/reader/tests/find-references.test.mjs` | The paper object is renewed five times → one round |
| `what_was_not_found_is_not_asked_again` | engine, `knowledge/facade/tests/references.rs` | An unknown entry, asked again on the same day → no request |
| `retry_after_is_followed` | engine, the scholar adapter's tests | 429 with `Retry-After: 30` → nothing for 30 s, then on |
| `the_list_goes_first` | engine, `knowledge/facade/tests/references.rs` | 34 entries → the list match first, single requests only for the rest |
| `waiting_is_said` | e2e, `e2e/references.mjs` | The source refuses during *Look up all* → "16 of 34 found", why it waits, and *Go on* |

#### 27. The Zotero sheet

- **Rule:** say within 100 ms what is happening.
- **Do:** the sheet opens at once with "Looking for Zotero…"; 300 ms to connect, on this computer only.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_closed_zotero_is_known_quickly` | engine, `workspace/adapters/zotero/tests/zotero.rs` | A port nobody listens on → "not running" in under 500 ms |
| `a_slow_zotero_is_waited_for` | engine, same file | Connects at once, answers after 2 s → its list |
| `the_sheet_opens_at_once` | e2e, `e2e/library.mjs` | Press *From Zotero* → the sheet in under 100 ms |

#### 28. Calls that are not needed

- **Rule:** state is told by an event, not asked by a timer.
- **Do:** the library opens before anything asks about papers; an event when the model's state changes; one listener
  for unfinished downloads.

| Test | Level and place | Given, when, then |
|---|---|---|
| `nothing_is_asked_before_a_library_is_open` | e2e, `e2e/speed.mjs` | A start → no `no_project_open`, each list asked for once |
| `the_state_of_the_model_comes_by_event` | engine, `inference/facade/tests/order.rs` | Start, ready, stop → three events in order |
| `a_quiet_window_asks_nothing` | e2e, `e2e/speed.mjs` | Chat open, 30 s without a touch → no call |

**Phase 3 is finished when** the start is within its budget three times, and an hour of reading with sources on
brings no 429 that was not said.

### Phase 4: nothing twice

Do 21 first: 16 uses it.

#### 21. Page text and citation marks

- **Rule:** the same input is worked out once.
- **Do:** text and marks of a page are kept by the file's hash in the Document engine, with a limit on memory. Two
  askers at the same time share one run.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_page_is_read_once` | engine, `document/facade/tests/intel.rs` | Glossary, methods and link check of one paper → each page read once |
| `two_askers_share_one_run` | engine, same file | Two calls at the same time → one run, the same answer |
| `recognised_text_replaces_what_was_kept` | engine, same file | A scanned page, then text recognition → the new text |
| `what_is_kept_has_a_limit` | engine, same file | A paper of 750 pages → memory stays under the limit |

#### 16. Checking links

- **Rule:** what does not need each other goes side by side, within a limit, and stops when nobody wants it.
- **Do:** pages from 21; several links in one question; one job at a time; end when the paper is left.

| Test | Level and place | Given, when, then |
|---|---|---|
| `links_are_checked_in_few_questions` | engine, `understanding/facade/tests/links.rs` | 40 links → at most 4 questions (now up to 13) |
| `leaving_the_paper_stops_the_check` | engine, same file | Cancel in the middle → no further question; what is done is kept |
| `a_checked_paper_is_not_checked_again` | engine, same file | Open it again → no question |
| `links_are_as_right_as_before` | engine, `understanding/facade/tests/review_score.rs` | The scored papers → the score does not fall |

#### 17. The Connected panel

- **Rule:** a slow part never holds back the quick ones; what costs is kept.
- **Do:** one pass over the vectors for all paragraphs, keeping the best three on the way; keep the result by paper,
  profile version, pack and pack version; one call when a paper opens, not two.

| Test | Level and place | Given, when, then |
|---|---|---|
| `one_pass_finds_the_same` | unit, `connections/adapters/pack` | 200 random questions → the same places and scores as today, ties too |
| `the_panel_opened_again_searches_nothing` | engine, `connections/facade/tests/pipeline.rs` | Open twice → one search |
| `a_new_pack_is_searched` | engine, same file | Install, replace or remove a pack → searched anew |
| `related_papers_do_not_wait_for_packs` | e2e, `e2e/connections.mjs` | A slow pack → related papers are there before it |
| `connected_panel` | e2e, `e2e/speed.mjs` | First opening **under 300 ms**, second **under 100 ms** |

#### 19. The library is read again after each change

- **Rule:** an event says what changed; the listener renews that.
- **Do:** patch the one paper; events within 50 ms are joined; the helpers do not call `refresh()` themselves.

| Test | Level and place | Given, when, then |
|---|---|---|
| `one_change_renews_one_paper` | unit, `ui/reader/tests` (new `library-refresh.test.mjs`) | A rename → no list is read, the row has the new title |
| `many_events_are_joined` | unit, same file | 50 events in 50 ms → at most one list |
| `a_paper_that_no_longer_fits_leaves_the_list` | unit, same file | Folder A on screen, the paper moves to B → gone from the list, counts right |
| `adding_from_the_web_reads_the_list_once` | e2e, `e2e/speed.mjs` | One paper → one `list_papers` (now 5) |
| `bus_missed_renews_everything` | unit, same file | The event `bus.missed` → the whole list, once |

#### 20. Summaries are read again at each step

- **Rule:** the same as 19.
- **Do:** the "digested" event names the paper; one store for all four listeners; `list_papers` is not part of it.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_finished_part_reads_one_summary` | unit, `ui/reader/tests` (new `digests.test.mjs`) | One event, four listeners → one `get_digest`, no list |
| `another_model_does_not_start_everything_again` | engine, `knowledge/facade/tests/knowledge.rs` | Change the model → finished summaries stay |

#### 22. A matrix is not kept

- **Rule:** what costs is kept with everything it was made from.
- **Do:** keep each cell by the paper's file, the question, the model and the prompt's version; four at a time with a
  server model, one with a local model; "Make again" for one cell.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_matrix_opened_again_asks_nothing` | engine, `knowledge/facade/tests/matrix.rs` | The same matrix twice → no question the second time |
| `a_new_column_asks_only_for_itself` | engine, same file | Add one question to 4 papers → 4 questions |
| `another_model_or_prompt_makes_a_new_cell` | engine, same file | Change each → asked again |
| `one_failed_cell_does_not_lose_the_rest` | engine, same file | One of 8 fails → 7 filled, one with *Try again* |
| `not_stated_is_looked_at_once_more` | golden, `golden_chat.rs` | Cells whose answer is in the paper → "Not stated" in at most one of ten |

#### 26. Marks are read twice

- **Rule:** use the answer you have.
- **Do:** take the set that `annotations_apply` returns; one command for the marks of all papers (contract first).

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_mark_is_one_call` | unit, `ui/reader/tests/annotations.test.mjs` | Draw, undo, redo → one call each, no reading |
| `highlights_of_the_library_are_one_call` | e2e, `e2e/speed.mjs` | 20 papers → one call |
| `a_mark_made_elsewhere_is_seen` | unit, same file as the first | An event for another change → read once |

**Phase 4 is finished when** every line of "Work that is done twice" (audit, §3) shows 1 in `e2e/speed.mjs`.

### Phase 5: the map

Solutions in `docs/design/faster-map-2026-12-24.md`; here only the rules and the tests.

#### 6. An empty window while the map is made

- **Rule:** say within 100 ms that something is being made.
- **Do:** §2 there. The old map stays while a new one is made.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_map_says_that_it_is_being_made` | e2e, `e2e/connections.mjs` | Open the map → a line in under 100 ms, gone when the map is there |
| `the_old_map_stays_while_a_new_one_is_made` | e2e, same file | Add a paper while it is open → never empty |
| `a_failed_map_can_be_tried_again` | e2e, same file | The call fails → the reason and *Try again* |

#### 1. The same work, repeated

- **Rule:** the same input is worked out once; a quicker way must find the same.
- **Do:** §3 there, with its trap about `A*` and loose accents.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_quick_search_finds_the_same_names` | unit, `connections/core` | From every word of texts with `A*`, loose accents, hyphens, plurals, lost ligatures, names inside names → the same as the old search |
| `the_links_are_the_same` | engine, `connections/facade/tests/map.rs` | The fixtures → the same links and scores |
| `telling_paragraphs_are_chosen_once` | unit, `connections/core` | One pair → chosen once for each paper |
| `map_made_anew` | e2e, `e2e/speed.mjs` | 20 papers **under 1 s**; 150 papers **under 10 s** (now about 70) |

#### 2. The finished map is not kept

- **Rule:** what is kept has everything it was made from in its key.
- **Do:** §4 there.

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_second_opening_makes_nothing` | engine, `connections/facade/tests/map.rs` | Open twice → made once |
| `each_change_makes_a_new_map` | engine, same file | One case each: profile, add, remove, restore, link, explanation, pack in and out, other library, both versions |
| `a_map_overtaken_by_a_change_is_not_kept` | engine, same file | A paper is added while the map is made → made again |
| `the_map_is_kept_over_a_restart` | e2e, `e2e/connections.mjs` | Restart, open → nothing made |
| `kept_map` | e2e, `e2e/speed.mjs` | Second opening **under 200 ms** |

#### 3. Texts are embedded one at a time

- **Rule:** side by side, within what the computer can do.
- **Do:** §5 there.

| Test | Level and place | Given, when, then |
|---|---|---|
| `eight_at_a_time_give_the_same_vectors` | golden, `inference` with the real e5 model | 64 texts both ways → cosine at least 0.9999 |
| `a_long_text_is_still_cut_at_512` | engine, `inference/adapters/llamacpp` | 2000 tokens among short ones → cut at 512, the others whole |
| `few_cores_get_fewer_slots` | unit, same place | 2, 4 and 16 threads → fewer slots on small computers |
| `embedding` | golden, by hand | 64 texts **under 0.7 s**, and the memory it takes written down |

#### 4. The same text is embedded twice

- **Rule:** take a vector that is there, but only for exactly the same text and model.
- **Do:** §6 there; Knowledge's contract first.

| Test | Level and place | Given, when, then |
|---|---|---|
| `vectors_that_are_there_are_taken` | engine, `connections/facade/tests/map.rs` | All passages indexed → nothing embedded |
| `another_model_embeds_everything` | engine, same file | Another embedding model → all embedded |
| `a_text_with_a_lead_is_not_the_same` | engine, same file | A lead before the passage, or a shortened paragraph → embedded itself |

**Phase 5 is finished when** the map keeps its budgets with 20 and 150 papers and has the same links as before.

### Phase 6: Discover

#### 15. One request at a time, and nothing shown

- **Rule:** the first result is shown at once; requests go side by side, within each source's limit.
- **Do:** the list match first; three or four requests at a time; works are published as they come (contract first).
- **Then, from 69 s to 54 s:** arXiv, which allows one request every few seconds, is asked last and only for a preprint.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_bibliography_is_matched_as_a_list` | engine, `connections/facade/tests/pipeline.rs` | 40 entries, 30 in the list match → at most 10 single requests |
| `works_come_one_by_one` | engine, same file | A source with 1 s for each answer → the first work before the last request |
| `never_more_than_four_at_a_time` | engine, same file | Count the open requests → at most 4, and 1 after a 429 |
| `the_order_does_not_change_the_result` | engine, same file | Answers in another order → the same works kept |
| `stop_keeps_what_was_found` | e2e, `e2e/connections.mjs` | *Stop* after five works → they stay, and *Go on* continues |
| `discover` | e2e, `e2e/speed.mjs` with recorded replies, 1 s each | First work **under 5 s**, a walk of 54 works **under 60 s** (now 261) |

#### 7. Discover starts only when asked

- **Rule:** work that starts by itself needs permission, goes on where it stopped, and gives way to the person.
- **Do:** §7 there. To decide before: a setting of its own, or part of "Look up references online" (§7.6).

| Test | Level and place | Given, when, then |
|---|---|---|
| `a_walk_is_ready_before_it_is_asked` | engine, `connections/facade/tests/pipeline.rs` | Sources on, a new profile → walk and links kept; opening asks nothing |
| `nothing_is_sent_without_permission` | engine, same file | Sources off, or a paper kept offline → no request |
| `opening_joins_the_running_walk` | engine, same file | Open it in the middle → one walk, its progress is shown |
| `a_restart_goes_on_where_it_stopped` | engine, same file | Stop after two of five papers → three are left |
| `a_few_failures_end_the_run` | engine, same file | A dead source → it stops, and nothing is shown to the person |
| `a_low_battery_waits` | engine, same file | Low battery → nothing starts |

**Phase 6 is finished when** a new paper has its walk ready without a click, and a day with it brings no refusal of a
source.

### Phase 7: smooth

#### 24. Scrolling drops frames

- **Rule:** find the cause by a recording before changing anything.
- **Do:** record a fast scroll in the window's performance tool; name the three longest blocks here; then fix. Look
  first at the text layer and the link marks of new pages.
- **Found by the recording (2026-12-25, a runner without a graphics card):**
  1. 349 ms: words with a character that no font has (a control character in the PDF). The browser looks for it in
     every font of the computer. The invisible word now has a space there; what is copied comes from the engine. The
     same for the private letters some fonts use for the pieces of tall brackets.
  2. 179 ms: the same, on the next page.
  3. 143 ms: the motion blur was a variable that every word of the page inherits, so each change styled all of them
     again. It is now a class that only the page pictures follow.
  4. 135–161 ms: the words of several new pages were laid out together, when the next scroll event read where the
     view is. Each batch of words is now laid out as it is made.
- **Left after the first round:** the same kind of stop, seldom (121 ms once in 13 on the laptop, 177 ms once in 24 on a
  runner): a scroll event still paid for the layout of what was changed before it.
- **Second round (2026-12-25, after a founder report: "it must be snappy", and the page colour jumped in):**
  1. The motion blur is gone, and so is the fade of the sharp page.
  2. In sepia the small picture of a page was white and only the sharp one was coloured. The engine now draws every
     picture of a page in the colours of the paper, in all five.
  3. While the paper moves only pictures are made (`ui/reader/src/viewer/rest.ts`): words, links and marks wait until
     it rests, and a page that flies by is not drawn sharp. The page it stops at is drawn before its neighbours.
  4. Drawn pages are kept in the coloured papers too, so going back is at once.

  | On the laptop, both versions fully optimised | Before | After |
  |---|---|---|
  | Late frames (over 25 ms) in a fast throw of 45, five paper colours | 2–6 | 1 |
  | Back to a page seen before is sharp after | 50–348 ms | at once |
  | Small pictures without the paper colour | 1 (sepia) | 0 |
  | Sharp after a fast throw down | 131–194 ms | 152–217 ms |
  | Words can be selected after a fast throw down | 131–194 ms | 285–349 ms |
  | First page, 4 papers, light and dark | 571–707 ms (16 times) | 534–655 ms (24 times) |
  | Stops over 100 ms while scrolling | 0 of 16 | 0 of 24 |

  Rows four and five are the price: pages flown past are not drawn, and words wait for the picture.
  Checked by `e2e/scroll.mjs` and `e2e/perf.mjs`.
  Measure only a build with the release profile as it is: without `lto` the engine draws up to twice as slowly.
- **The first page:** more than twenty listeners were set up at the host, one call each, before the first page was asked
  for. The window now has one (`ui/reader/src/fan-out.ts`).

| Test | Level and place | Given, when, then |
|---|---|---|
| the check of long tasks that is there | e2e, `e2e/perf.mjs` | No block over **100 ms** (now up to 203 on the audited paper): add a fixture that fails today |
| `frames_while_scrolling_fast` | e2e, `e2e/perf.mjs` | Under 5 % of frames over 50 ms (now 21 %) |
| `text_can_be_selected_after_a_scroll` | e2e, `e2e/selection.mjs` | Stop and drag at once → the right words |

#### 40. Text selected right after a scroll copies nothing

- **Cause:** a fault of the check, as far as found: on a page wider than its pane it began to drag at a word that was cut
  off, so the press landed beside the page. If the corrected check still copies nothing, this is a problem of the app.
- **Rule:** a check presses only what a person can see.
- **Do:** `text_can_be_selected_after_a_scroll` (`e2e/selection.mjs`) takes only words inside the pane.

#### 25. Changing the layout takes a second

- **Rule:** the page in view first, sharp; everything else after.
- **Do:** measure how much is the wait of 180 ms, the drawing, and the rest. A single press of a button need not wait;
  a pinch and the wheel do.

| Test | Level and place | Given, when, then |
|---|---|---|
| `the_page_in_view_is_drawn_first` | e2e, `e2e/perf.mjs` | Zoom out → the page in view is asked for before its neighbours |
| `a_pinch_draws_once` | e2e, `e2e/reader.mjs` | Ten steps quickly → pages drawn once at the end |
| `the_place_stays` | e2e, `e2e/reader.mjs` | Zoom, one page, two pages, split → the same line stays in view |
| `layout_change` | e2e, `e2e/speed.mjs` | Page in view sharp in **under 500 ms** (now about 1000) |

#### 23. A question to the library

- **Rule:** show what code finds at once; the model puts it in order after.
- **Do:** papers from the search at once; places in the papers side by side; long forms from the paper's glossary; check
  that words are not stuck together when an answer is put together.

| Test | Level and place | Given, when, then |
|---|---|---|
| `papers_are_shown_before_the_model_answers` | e2e, `e2e/find.mjs` | A model that takes 10 s → papers in **under 1 s** |
| `places_are_looked_for_side_by_side` | engine, `knowledge/facade/tests/passages.rs` | 3 papers, 2 s each → about 2 s, not 6 |
| `a_short_form_stands_for_what_the_paper_says` | engine, `knowledge/facade/tests/meanings.rs` | The paper explains it → these words in the answer |
| `pieces_are_joined_with_their_spaces` | engine, `inference/adapters/remote/tests/remote.rs` | Pieces with and without spaces → the text as it was sent |
| `the_right_paper_first` | golden, `golden_chat.rs` | Ten questions over ten papers → the right one first in at least nine |

**Phase 7 is finished when** all budgets of §4 are kept.

### Phase 8: the release

1. `cargo xtask check`, then every end-to-end suite on the built app.
2. The 24 questions and the two-part questions, with an API model and with a local one.
3. **The audit again:** every control of `docs/design/app-audit-controls-2026-12-25.md`, on the installer. No
   "Fails", "Wrong" or "Poor" is left, and nothing is slower than before.
4. What the audit could not test (its §10) is tried by hand at least once.
5. An update over 0.2.0 with a copy of a real library: papers, marks, notes and chats are all there.

**State (2026-12-25):**

| Item | State |
|---|---|
| 1 | Commit 8ae67fd, run 51772791904: Windows, Linux and macOS (also the newest macOS) all pass; the update over 0.2.0 passes; on the installed app 7 of 8 suites pass. The speed suite fails in one check: *Discover*, every work found, took 69 s, the goal is 60 s (goal 15). Mended after that: 54 s, and all 12 suites pass on the installed app (run 51815707418) |
| 2 | Local model (Qwen3-4B): 17 of 19 right and 5 of 5 refusals, 5 of 6 two-part questions. API model: the 24 questions were asked three times in both modes: `docs/accuracy.md`, "With a model on a server" |
| 3 | Done on the installer: `docs/design/app-controls-after-fixes-2026-12-25.md`. No "Fails", "Wrong" or "Poor" is left. The explanation of a table took 18–22 s (before the fixes 5–8 s, unchecked); its checks now run side by side: 5–12 s, first words after 1.3–6.3 s |
| 4 | Most of it tried; what is still open is listed in the same document |
| 5 | Done on a GitHub runner, 0.2.0 to this version: papers, folders, tags, a note, a mark and a chat are all there. A copy of a real library was opened by this version: every row is unchanged |

## 4. The numbers to reach

"Goal" is a target, not a promise: it is checked after each phase.

| What | 0.2.0 | 0.2.1 | Now † | Goal | Problem |
|---|---|---|---|---|---|
| Library seen after the start | 3.3–3.8 s | 3.3 s * | 0.6–0.7 s | 1.5 s | 14 |
| Click on a folder | 172–196 ms | 180 ms * | 13 ms | 80 ms | 18 |
| Map, made anew, 20 papers | 3.6–4.0 s | 3.8–4.5 s | 0.2 s | 1 s | 1 |
| Map, opened again | 3.6–4.0 s | 3.8–4.5 s | 0.16–0.2 s | 0.2 s | 2 |
| Connected panel | 0.9–1.7 s | | 5–6 ms, then 4 ms | 0.3 s, then 0.1 s | 17 |
| Discover, 1 level × 10 | 261 s | | first work 2.4 s, all 54 s | first work 5 s, all 60 s | 15 |
| Checking links, 95 % under | 75.9 s | | not measured in the app | 20 s | 16 |
| Matrix opened again | 22.1 s | 2.7 s, 8 questions * | 23 ms, 0 questions | 0.2 s | 22 |
| Question to the library, first papers | 16.7–22.8 s | | not measured | 1 s | 23 |
| Zotero closed, sheet seen | 2.1 s | | not measured | 0.1 s | 27 |
| Zoom out | 1.1 s | | 0.14 s | 0.5 s | 25 |
| Fast scrolling, frames over 50 ms | 21 % | | at most 0.6 % | 5 % | 24 |
| *Understanding*, right of 19 | 12 | | 17 | as many as *Facts*, or one fewer | 9 |
| *Suggest*, tries with a text | 0 of 5 | | a text each time in the check, stand-in model | 5 of 5 | 10 |
| List calls for one added paper | 5 | 7 * | 1 | 1 | 19 |

\* `e2e/speed.mjs`: 20 made-up papers, a stand-in model that answers after 0.3 s. The other numbers are of a real
library, so compare a starred one only with a later run of the same suite. That run also gave: 21 calls for the
highlights of the library (goal 1), 15 `inference.status` calls in 30 quiet seconds (goal 0).

† `e2e/speed.mjs` on a GitHub Windows runner, 2026-12-25: the same made-up papers as the starred column, another
computer. A real library on the laptop was not measured again.

## 5. To decide

- Problem 7: background lookups as a setting of their own, or part of the one that allows sources.
- Problem 13: whether papers already in the library are looked up by themselves or after a question.
- Problem 9: how much text an API model may get. More is slower and costs more; the 24 questions will show where
  it stops helping.
