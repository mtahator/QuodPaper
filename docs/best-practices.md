# Best practices, by kind of work

What to do **every time** something of this kind is made or changed. One recipe per kind; `docs/project-map.md` says which recipes a topic needs (`practice:`). `cargo xtask practices` checks that every recipe is complete and that every test it names exists; CI and `cargo xtask release` refuse a build when it fails.

- `cargo xtask practices` lists the recipes and checks them; `cargo xtask practices popup` prints one.
- A recipe has **read** (first), **do**, **never**, **proof** (tests that hold it) and **done** (what is run).
- A founder report or a bug that a recipe should have prevented changes the recipe in the same commit (see *bug*).

---

## page A new page or view
tags: page, screen, view, tab, library
- read: design language §2 (frame), §5.4 (boxes), §8 (components), §12 (words); the topics it touches in the project map
- do: build it from kit components; give it empty, loading, error and offline states; every text through `t()`
- do: show something within 100 ms and fill it as results come; say what is happening when it takes longer; a slow part never holds back the quick ones; what was there stays until the new is ready, and a failure has a *Try again*
- do: nothing that can load later (a model, a list, a program on this computer) stands before the window or a sheet; what needs it waits for it by itself
- do: give every action a name, a tooltip, a key and a place in the command palette; Esc leads back
- do: an action (key, palette, menu) acts on what is on screen: the paper of the focused pane, never one behind the Library or in a tab at the back; a card over a paper closes when the paper leaves the screen
- do: keep what was found or written when the person goes elsewhere and comes back (state outside the view)
- do: one word for one thing; a text about the machine is made from what is really used (the model that answers, not the one that is installed); every control has a name, fields and lists too (a placeholder is none)
- do: only typed text waits before it searches; a click never does, and a late answer never replaces a newer one
- do: add it to `e2e/layout.mjs` (name under PARTS, file under `covers:`)
- do: after a new size the page in view is drawn first and sharp, its neighbours after; a press is drawn at once, a gesture when it ends; the place stays
- never: a width or a colour on content; work on the interactive path that could be in the background
- never: a class on the app root (focus mode and the like) with the name of a part's class; the root holds every part
- proof: `test:the_window_does_not_wait_for_models` `test:related_papers_do_not_wait_for_packs` `test:the_first_page_waits_for_its_model` `test:a_closed_zotero_is_known_quickly` `test:the_sheet_opens_at_once` `test:the_map_says_that_it_is_being_made` `test:the_old_map_stays_while_a_new_one_is_made` `test:a_failed_map_can_be_tried_again` `test:the_page_in_view_is_drawn_first` `test:a_pinch_draws_once` `test:the_place_stays` `test:every_part_opens` `test:nothing_spills_out_of_its_box` `test:paper_keeps_room` `test:coming_back_keeps_what_was_found` `test:commands_act_on_the_paper_on_screen` `test:the_app_state_classes_belong_to_no_part` `test:every_control_has_a_name` `test:one_word_for_a_folder` `test:texts_name_the_model_in_use` `test:a_click_does_not_wait` `test:typing_asks_once` `test:an_older_answer_does_not_replace_a_newer_one`
- done: `node e2e/layout.mjs`, `node e2e/screens.mjs`, the page's own suite

## popup A pop-up: card, popover, menu or toolbar
tags: popup, popover, card, menu, tooltip, selection bar
- read: design language §8 (Popover, Card, Menu), §11 (AI cards), §17.7 (transient things)
- do: open next to its anchor without covering it, inside the window on every side; one of a kind at a time
- do: close on Esc and on a click elsewhere; a hover pop-up also on scroll and on leaving; give the focus back
- do: work with touch (a tap opens what a hover opens) and with the keyboard
- do: stop the work it started when it closes
- do: a field in it keeps typing and caret keys, a focused button keeps Space; a key handler around it asks `fieldKeeps` (the keymap) or `pageTakes` (the page)
- do: what is typed in it is stored whatever closes it (Esc, a click elsewhere, another tab), never only when the field is left
- do: a toast with Undo stays 10 s and waits while it is pointed at or focused (`showToast(…, ms)`); Ctrl+Z where the change was made undoes it too, once
- do: every action says that it worked or why not; an empty `catch` on something the person pressed is not allowed
- never: open by itself; change the zoom or the place in the paper; a layer over the page that takes the pointer
- proof: `test:nothing_leaves_the_window` `test:card_does_not_cover_the_word` `test:esc_closes` `test:hover_popover_closes_on_scroll` `test:text_not_covered` `test:a_field_in_the_page_keeps_its_keys` `test:a_comment_is_kept_when_the_card_closes` `test:a_toast_waits_while_it_is_held` `test:the_last_library_change_is_undone_once` `test:copying_text_says_so` `test:a_failed_copy_is_said`
- done: `node e2e/layout.mjs`, the suite of the part it belongs to

## dialog A dialog or a sheet
tags: dialog, sheet, settings, form, confirm
- read: design language §9.9, §9.8 (undo instead of confirm), §5.4
- do: use the kit's `Dialog`: 440 px to ask one thing, `size="lg"` for settings, lists and forms
- do: Esc and Tab work wherever the focus is, also when the focused button goes away; a box that is not the kit's `Dialog` takes its keys from `dialogKeys`; of two dialogs only the top one has the keys, and what is behind a dialog has none (`dialogOpen`); on a Mac Tab is moved here at every step (`tabTo`), since its own passes over buttons
- do: take what is needed out of the dialog's state before closing it (after closing, its state is gone)
- do: press every button of it in a test, the confirming one too
- do: name the buttons with verbs; first focus on the safe or main one; Esc cancels
- do: keep rows 8 px apart; let a row's control wrap under its text
- never: content with a width of its own; a dialog where undo is possible; a dialog that cannot be closed
- proof: `test:nothing_spills_out_of_its_box` `test:no_control_is_cut_off` `test:controls_do_not_touch` `test:deleting_a_folder_keeps_the_papers` `test:esc_closes_after_the_focused_button_went_away` `test:tab_stays_in_the_dialog` `test:tab_stops_at_every_control_of_a_dialog_on_a_mac` `test:esc_closes_only_the_top_dialog` `test:no_key_reaches_the_library_behind_a_dialog`
- done: `node e2e/layout.mjs`, the suite that presses its buttons

## panel A side panel or a list in it
tags: panel, sidebar, list, thumbnails, contents
- read: design language §2 (panels, room for the paper), §10.4 (lists)
- do: start anew when another document is shown: state, pictures and observers are keyed by the document
- do: a request handed to a panel (a quote to insert, a place to show) is taken once by what carries it out; a panel opened again finds nothing to do
- do: draw only what is near the view; keep the shape of what will come (no jumps)
- do: remember width and choice; leave the paper its 320 px
- never: state of one document shown for another; a list keyed by objects that are made anew (key by number or id); a request kept in a signal that every new reader acts on
- proof: `test:thumbnails_keep_the_shape` `test:paper_keeps_room` `test:a_quote_goes_into_the_notes_once`
- done: `node e2e/layout.mjs`, `node e2e/pages.mjs`

## setting A setting
tags: setting, preference, option
- read: design language §9.9; the contract of the engine it belongs to
- do: say what it does in plain words; show its effect at once; keep it over a restart
- do: give it a good default, so that nobody has to set it; find by machine what can be found (files, models, sizes)
- do: say what was found, what cannot be used and why
- never: write a setting that the person did not change, from a value that may not have loaded yet
- never: ask for an exact file name or folder level; a choice that silently does nothing
- proof: `test:choices_survive_a_restart` `test:the_order_can_be_changed` `test:folder_is_searched_with_its_sub_folders` `test:models_are_listed_and_suggested` `test:a_slow_setting_is_not_overwritten` `test:the_setup_keeps_what_was_not_touched` `test:the_setup_writes_what_was_chosen`
- done: `node e2e/layout.mjs`, the suite of the setting

## command A command of an engine
tags: command, bus, contract, api, allowed
- read: programming guideline Part 2; the engine's CONTRACT.md
- do: contract first (input, output, errors, events, guarantees, changelog), then schema (`cargo xtask gen`), then code
- do: make it cancellable; stream when it takes longer than 100 ms; check every input at the border
- do: list it in `allowed-commands.json` only when the window needs it
- do: take every usual way of writing something (a number with its address, version or prefix); refuse what is none
- do: tell a state by an event when it changes; the window asks once and then listens, never by a timer
- never: an untyped error; blocking work on the async threads; a lock held over an await
- proof: `test:the_state_of_the_model_comes_by_event` `test:a_quiet_window_asks_nothing` `test:nothing_is_asked_before_a_library_is_open` `test:cancel_stops_the_answer` `test:what_cannot_work_is_refused` `test:errors_follow_the_contract` `test:every_way_to_write_an_arxiv_number` `test:a_number_that_is_none_is_refused`
- done: the engine's tests, `cargo xtask schema-check`, `cargo xtask arch-check`

## engine An engine or an adapter
tags: engine, crate, adapter, port
- read: programming guideline Part 1; `cargo xtask arch-check` (layers)
- do: contract, core (pure), adapters (I/O), facade (bus); a fake or Replay of every port before the real one
- do: keep the operating system behind `ep-os`
- do: look in topic #shared before writing a helper; what two engines need goes there once
- never: another engine's core or facade; a test that needs the network, a GPU or a private file to pass
- proof: `test:breaking_the_engine_order_fails` `test:finds_cfg_and_std_os` `test:replay_answers_recorded_tasks_and_refuses_others`
- done: `cargo xtask arch-check`, the engine's conformance suite

## fact Something read from a document
tags: page size, text, label, geometry, pdf, extraction
- read: ADR-003; the topics #pages, #text, #labels
- do: one source for one fact; when there are two ways to get it, test them against each other on every fixture
- do: make a fixture for every real file that broke it (written by us, never the user's file)
- do: cover turned pages, inherited boxes, crop boxes, landscape, odd sizes, empty and damaged files
- do: text is given in the order it is read, not the order it is drawn: right-to-left lines (Persian) are read from where their letters stand, and code that walks along a line goes both ways
- do: details of a paper come from the best source there is, and say which one; what a person typed stays, and what is missing is said
- never: a fact that changes when background work finishes
- proof: `test:quick_sizes_and_full_geometry_agree` `test:page_sizes_stay_the_same_after_preparation` `test:damaged_and_empty_files_give_typed_errors` `test:right_to_left_text_is_read_in_logical_order` `test:what_a_person_typed_stays` `test:all_styles_have_authors_and_year` `test:a_name_is_not_a_title`
- done: `cargo test -p ep-document-adapter-pdfium -p ep-document`, `node e2e/pages.mjs`

## longwork Something that takes time
tags: search, background, stream, progress, large document
- read: design language §17.1–17.3; programming guideline 4.1a
- do: first result at once, nearest to the reader first, then the rest; a newer request ends the older one
- do: the same input is worked out once (vectors, page text, paragraphs): before a loop over pairs, not in it; what another engine has made of the very same input is taken; two who ask at the same time share one run, and what is kept in memory has a limit
- do: requests that do not need each other go side by side, within a limit (four to scholarly sources, one after a source asked to wait), and their order never changes the result; what code finds is shown before a model is asked; what was found stays when the person stops
- do: what failed is remembered with its time and not asked again soon; 429 and `Retry-After` are followed, and said where a person waits
- do: record before changing: a slow spot is named by a measurement (`longest_blocks` of `e2e/perf.mjs`), then fixed; what many elements need is made in short turns
- do: background work in the background lane, in pieces, cancellable; one run for one result; it stops when nobody wants the result any more (the paper was left), and goes on from there the next time
- do: many small questions to a model go together in a few, side by side within what the model can do at once
- do: work that starts by itself is kept piece by piece, goes on where it stopped, waits on a low battery, and shows one quiet line; it sends nothing without permission, gives way to what the person asks, is joined by it and not made twice, and ends after a few failures
- do: limit depth, number and time, and say so when a limit was reached
- never: wait for everything; the same work twice; small reads or seeks by the hundred thousand
- proof: `test:the_bibliography_is_matched_as_a_list` `test:works_come_one_by_one` `test:never_more_than_four_at_a_time` `test:the_order_does_not_change_the_result` `test:stop_keeps_what_was_found` `test:retry_after_is_followed` `test:what_was_not_found_is_not_asked_again` `test:waiting_is_said` `test:nothing_is_sent_without_permission` `test:opening_joins_the_running_walk` `test:a_restart_goes_on_where_it_stopped` `test:a_few_failures_end_the_run` `test:a_low_battery_waits` `test:telling_paragraphs_are_chosen_once` `test:a_page_is_read_once` `test:two_askers_share_one_run` `test:what_is_kept_has_a_limit` `test:links_are_checked_in_few_questions` `test:leaving_the_paper_stops_the_check` `test:leaving_the_paper_stops_its_review` `test:one_pass_finds_the_same` `test:the_quick_search_finds_the_same_names` `test:vectors_that_are_there_are_taken` `test:find_streams` `test:papers_are_shown_before_the_model_answers` `test:places_are_looked_for_side_by_side` `test:frames_while_scrolling_fast` `test:words_are_made_in_short_turns_the_page_in_view_first` `test:interactive_requests_go_before_background_work` `test:real_models_are_found_below_the_folder` `test:a_paper_closed_too_early_is_gone_on_with_the_next_time` `test:reading_stays_fluid`
- done: `node e2e/large.mjs` with the budgets of §17.3

## ai A feature with a language model
tags: ai, llm, model, explain, prompt
- read: design language §11; `engines/inference/CONTRACT.md`
- do: ask through `ep-inference-client`; the words of a prompt in `prompts.toml` with a version
- do: on request only; paper text only in the data section; facts checked by code; status in words
- do: Stop ends the model, not only the card; a Replay test for every path
- do: where a model ranks or chooses, add what code can count (words, numbers, kinds); show what code alone finds first
- do: work without a model as far as possible, and say so; background answers wait for people
- do: try it with as many papers as a person has (40 and more), and with another program holding the graphics memory
- do: one model, kept loaded; measure the free memory before loading another; a second choice for when it does not fit
- do: say a failure in plain words with Try again; a part that fails does not lose the rest
- do: look at real output with a real paper before the page is built, and again in the finished page
- do: let code compute and write what can be computed (numbers, units, cells); the model only says what is meant, from names that exist
- do: leave out what the model added: a number or a meaning that does not stand in what it was given
- do: a model that thinks needs room for it; an empty or cut answer is tried again and then said, never shown
- do: passages before summaries; the room goes by the model; before "not in the paper" the passages are read alone; a refusal is never "supported"
- do: each part of a question gets an answer or "not in the paper"; a search is not made twice
- do: whether a model is there is asked for the kind of work (`canAnswer`): here or on the server it goes to
- do: what code can read or change (cells, digits) is not left to the model
- never: text from a paper in an instruction; local-only text to a remote backend; "checked" without a check
- proof: `test:work goes where the engine says` `test:each_mode_keeps_its_own_choices_and_uses_only_its_own_models` `test:every_answer_has_room_on_a_server` `test:an_answer_that_stays_empty_is_an_error` `test:passages_stand_before_summaries` `test:passages_alone_before_giving_up` `test:a_refusal_is_never_supported` `test:both_halves_are_searched` `test:a_missing_half_is_said` `test:a_half_that_could_not_be_asked_is_said` `test:a_half_taken_out_by_the_check_is_said` `test:the_cells_are_what_open_as_table_shows` `test:digits_become_latin` `test:data_is_a_labelled_section_after_the_question` `test:one_failed_cell_does_not_lose_the_rest` `test:local_only_never_goes_to_a_remote_backend` `test:a_wrong_draft_is_corrected_from_the_paper` `test:stop_ends_the_answer` `test:what_a_person_asks_goes_before_background_answers` `test:finding_works_without_a_model` `test:a_full_memory_means_the_next_model` `test:all_papers_of_a_library_are_sorted` `test:a_part_that_cannot_be_read_does_not_lose_the_others` `test:a_table_answers_with_its_cells` `test:a_number_from_nowhere_is_left_out` `test:an_abbreviation_is_spelled_as_the_paper_does`
- done: the engine's tests, the golden set with the real model, `node e2e/explain.mjs` and `node e2e/objects.mjs` with and without a model

## file A file or program from outside
tags: download, model, native, gguf, pdf, licence, security
- read: the topics #natives and #models; programming guideline Part 6
- do: pin address and SHA-256 of what is shipped or downloaded; keep its licence text with the app
- do: treat every file as untrusted: check lengths, limit sizes, read headers before contents
- do: start other programs on this machine only, with a one-time key, tied to the app's life
- do: take several files each on its own (`eachFile`): one that fails is named, by its name and why, in one message after the others are added
- never: trust a file name to say what a file is; a full path or an engine's raw message in what the person reads
- proof: `test:broken_headers_are_errors_never_crashes` `test:the_sidecar_is_loopback_only_with_its_own_key` `test:model_process_ends_with_the_app` `test:each_file_of_a_batch_is_added_on_its_own`
- done: `cargo deny check`, the engine's tests

## data Something kept on disk
tags: migration, storage, library, settings file
- read: ADR-010; `engines/workspace/CONTRACT.md`
- do: write to a new file and rename; numbered migrations; take over what an older version wrote
- do: what costs more than 100 ms is kept with everything it was made from in its key; each of these has a test that makes it anew; what was overtaken by a change while it was made is not kept
- do: an event says **what** changed; a listener renews that and nothing else, joins many that come together, and renews all only when events were lost (`bus.missed`)
- do: use the answer you have: a command that changes something gives the new state, and who has it does not read it again
- do: what a model answered is kept with the file, the question, the model and the version of the prompt; one part can be made again
- do: undo instead of asking; delete for good only later; every change in the library can be undone in place (Ctrl+Z, once)
- do: a list of papers is always the papers **in the library**: what is kept of removed ones never leaves the engine, and is there again when they come back
- do: what is hashed is read back exactly as it was written (numbers too); a large input is logged by size and hash
- do: damage of a log or a cache never locks a person out: keep it aside, begin a new one, say so in the app's log
- never: change the user's own files or folders without being asked
- proof: `test:each_change_makes_a_new_map` `test:a_new_pack_is_searched` `test:the_panel_opened_again_searches_nothing` `test:one_change_renews_one_paper` `test:many_events_are_joined` `test:bus_missed_renews_everything` `test:a_finished_part_reads_one_summary` `test:a_mark_is_one_call` `test:a_mark_made_elsewhere_is_seen` `test:a_matrix_opened_again_asks_nothing` `test:another_model_or_prompt_makes_a_new_cell` `test:a_map_overtaken_by_a_change_is_not_kept` `test:a_paper_read_anew_makes_a_new_map` `test:the_kept_map_is_read_from_the_disk_after_a_restart` `test:the_map_is_kept_over_a_restart` `test:any_number_survives_being_written_and_read` `test:a_broken_log_is_kept_aside_and_work_goes_on` `test:large_inputs_are_recorded_by_size_and_hash` `test:remove_restore_and_purge_on_next_open` `test:the_order_is_kept_and_can_be_automatic_again` `test:forgetting_a_folder_touches_nothing_on_disk` `test:a_removed_paper_is_not_found_and_a_restored_one_is` `test:the_library_chat_goes_on_without_a_removed_paper` `test:asking_the_library_after_removing_a_paper` `test:a_removed_paper_is_not_on_the_map` `test:no_paper_on_the_map_is_named_by_an_id` `test:a_rename_is_undone_with_ctrl_z` `test:ctrl_z_in_a_field_stays_in_the_field`
- done: the engine's tests, restart in the end-to-end suite

## test A test
tags: test, e2e, check
- read: programming guideline 5.4
- do: see it fail once, on the version that has the bug; then see it pass
- do: use real input (mouse, keys, wheel, touch) and the built app; measure what the user sees
- do: check that the step happened (the zoom changed, the page was reached) before checking its result
- do: begin clean: absolute folders of its own, cleared before the run; nothing is remembered from the last one
- never: a timing taken while compiling; a longer wait instead of a cause; a test that cannot fail
- proof: `test:words_fit_after_zoom` `test:project_map_is_current`
- done: the checks of the changed topics (`cargo xtask topics --changed`)

## bug A bug or a founder report
tags: bug, report, fix, root cause
- read: the topic in the project map; the document that should have prevented it
- do: reproduce it; find the cause in the code **and** the document or rule that allowed it
- do: look for the same mistake everywhere else; fix all places
- do: rule and recipe first, then a test that fails, then the fix, then the map
- never: a fix without a test; a rule without a check
- proof: `test:practices_are_complete_and_proven` `test:project_map_is_current`
- done: `cargo xtask topics --changed` and its checks, `cargo xtask practices`

## release A release (installer)
tags: release, deploy, installer, ci, push
- read: CONTRIBUTING.md
- do: `cargo xtask release`: it runs every check below, in order, stops at the first failure and builds the installer only after the last one
- do: commit first; the report names the commit and the installer's SHA-256
- never: an installer from uncommitted code; skip a check or a hook
- proof: `test:a_release_stops_at_the_first_failure` `test:every_suite_is_part_of_a_release`
- done: format, lint, architecture, schemas, practices, licences, unused dependencies, all tests, interface checks, build, every end-to-end suite, installer
