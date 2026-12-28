# Workspace engine — contract

Version: 0.20.0      Stability: experimental      Tier: T1
Crates: `ep-workspace-contract` (types), `ep-workspace-core` (format, classification, schema), `ep-workspace-zotero` (adapter: reads Zotero), `ep-workspace` (facade)

## Purpose
Libraries and projects: the folders that hold the user's papers, their managed copies and the record of what happened (ADR-010).

## Commands
All experimental. Errors are `CommandError::Failed { kind }` with the kinds below.

| Command | Input → Output | Permission |
|---|---|---|
| `workspace.create_project` | `{ folder, name, kind: library \| project }` → `ProjectInfo` (and opens it) | create |
| `workspace.open_project` | `{ folder }` → `ProjectInfo` | read |
| `workspace.open_default_library` | `null` → `ProjectInfo` (created on first run in the app data folder) | create |
| `workspace.current` | `null` → `ProjectInfo` or `null` | read |
| `workspace.classify` | `{ path }` → `{ kind: pdf \| unsupported, size }` (by content) | read |
| `workspace.add_file` | `{ path, source_url? }` → `{ paper: Paper, already_present }` | create |
| `workspace.get_paper` | `{ id }` → `Paper` | read |
| `workspace.list_papers` | `{ limit?, offset, collection?, tag?, query?, sort }` → `[Paper]` | read |
| `workspace.set_paper_file` | `{ id, file }` → `Paper` (a new version of the managed copy, already in the blob store, e.g. from `document.annotate`; the previous version is kept and listed in `paper_version`) | create |
| `workspace.get_notes` | `{ paper }` → `PaperNotes { paper, text, version, modified_ms? }` (empty, version 0, when nothing was written) | read |
| `workspace.save_notes` | `{ paper, text, base_version? }` → `PaperNotes` (a new version; refused with `conflict` when `base_version` is given and the notes moved on) | create |
| `workspace.notes_history` | `{ paper }` → `[NotesVersion { version, saved_ms, chars, preview, changed }]`, newest first (`preview` the start of the text with its lines, `changed` the first line not in the version before) (one entry per minute of editing, at most 200) | read |
| `workspace.notes_version` | `{ paper, version }` → `PaperNotes` (the text of one earlier version, `modified_ms` when it was saved; `not_found` when it is no longer kept) | read |
| `workspace.restore_notes` | `{ paper, version }` → `PaperNotes` (the old text as a new version) | create |
| `workspace.set_paper_metadata` | `{ id, title?, authors?, doi?, pages?, year?, venue?, source, looked_up? }` → `Paper` (`looked_up`: what scholarly sources said, kept as `Paper.looked_up_ms`; what a person typed or Zotero gave then stays, and only what is missing is filled in; also used to rename: `title`, `source: "user"`; an empty `title` takes it away and an empty `source` is "not known", for undo; signs broken on their way, `â€™` and `&amp;`, are put right, except with `source: "user"`: what a person types is kept as typed) | create |
| `workspace.remove_paper` | `{ id }` → `null`: the paper leaves the library at once (lists and counts no longer show it); it can be brought back with `restore_paper`, or by adding its file again, until the library is next opened by a program while no other program has it open; then removed papers, their managed copies and their attachment rows are deleted for good | create (undoable) |
| `workspace.restore_paper` | `{ id }` → `Paper`: undo of `remove_paper` | create |
| `workspace.save_digest` | `{ paper, data }` → `null`: kept as `digests/<paper id>.json` in the library folder, next to the managed copy (at most 4 MB; made and read by the Knowledge engine; goes when the paper is purged) | create |
| `workspace.get_digests` | `{ papers? }` → `[PaperDigest { paper, data }]` | read |
| `workspace.save_figures` | `{ paper, data }` → `null`: what was seen in the paper's figures, kept as `figures/<paper id>.json` (as `save_digest`; made and read by the Understanding engine) | create |
| `workspace.get_figures` | `{ papers? }` → `[PaperDigest { paper, data }]` | read |
| `workspace.save_outline` / `get_outlines` | as `save_digest` / `get_digests`, kept as `outlines/<paper id>.json` (the AI outline and the file hash it was made from; written by the Knowledge engine) | create / read |
| `workspace.save_matrix` / `get_matrices` | as `save_digest` / `get_digests`, kept as `matrices/<paper id>.json` (the paper's cells of the matrix, with what each was made from; written by the Knowledge engine) | create / read |
| `workspace.save_meanings` / `get_meanings` | as `save_digest` / `get_digests`, kept as `meanings/<paper id>.json` (what a person said the paper's abbreviations stand for; written by the Knowledge engine) | create / read |
| `workspace.save_references` / `get_references` | as `save_digest` / `get_digests`, kept as `references/<paper id>.json` (what is known of the paper's reference list; written by the Knowledge engine) | create / read |
| `workspace.save_chat` | `{ id, papers, data }` → `null`: a chat with papers, kept as `chats/<id>.json` (`id`: letters, digits and `-`; at most 4 MB; `papers` its scope; stays when a paper is purged) | create |
| `workspace.get_chats` | `{ ids?, paper? }` → `[KeptChat { id, papers, data }]` (all, those named, or those about a paper) | read |
| `workspace.remove_chat` | `{ id }` → `null` (asked in the interface, as removing a paper) | create |
| `workspace.add_provenance` | `Provenance { id, paper?, kind: question \| answer \| explanation \| summary \| annotation, at_ms, text, model?, assets: ["task@version"], sources: [SourceRef { paper?, page, quote }], chat?, edited? }` → `null`: one AI output or annotation change, kept as `provenance/<id>.json` in the library folder (`id`: letters, digits and `-`; text at most 20 000 characters) | create |
| `workspace.provenance` | `{ paper?, limit? }` → `[Provenance]` (newest first; 500 when no limit) | read |
| `workspace.edit_provenance` | `{ id, text }` → `Provenance` (the person's correction kept in `edited`, beside the original; an empty text takes it back) | create |
| `workspace.forget_provenance` | `{ ids }` → `null` | destructive |
| `workspace.create_collection` / `rename_collection` | `{ name, parent? }` / `{ id, name }` → `Collection` (a folder; names are unique in one place) | create |
| `workspace.move_collection` | `{ id, parent? }` → `Collection` (never into itself or its own folders; at most 12 deep) | create |
| `workspace.apply_folders` | `{ groups: [{ papers, collection? \| new?: { name, parent? } }] }` → `AppliedFolders { created, before }`: each group goes into an existing or a new folder, or out of all folders; **all of it or nothing**; a paper is then in that folder only | create (undoable) |
| `workspace.undo_folders` | `AppliedFolders` → `null`: the papers go back, folders made for it go when nothing else is in them | create |
| `workspace.remove_papers` / `restore_papers` | `{ ids }` → `null`: several at once, as `remove_paper` / `restore_paper` | create (undoable) |
| `workspace.delete_collection` | `{ id }` → `null` (the folders in it go too; papers stay in the library) | **destructive** (the policy asks first) |
| `workspace.list_collections` | `null` → `[Collection { id, name, parent?, papers, created_ms }]` | read |
| `workspace.add_to_collection` / `remove_from_collection` | `{ collection, papers }` → `Collection` | create |
| `workspace.set_tags` | `{ paper, tags }` → `Paper` (tags trimmed, unique ignoring case) | create |
| `workspace.list_tags` | `null` → `[TagCount { tag, papers }]` | read |
| `workspace.get_reading_state` | `{ paper }` → `ReadingState { location?, zoom?, view_mode, bookmarks, opened_ms? }` | read |
| `workspace.save_reading_state` | `{ paper, location?, zoom?, view_mode }` → `null` (also marks the paper opened now) | create |
| `workspace.add_bookmark` / `remove_bookmark` | `{ name, location }` → `Bookmark` / `{ id }` → `null` | create |
| `workspace.record_reading` | `{ paper, page, seconds }` → `ReadingStats` (at most 300 s counted per report) | create |
| `workspace.reading_stats` | `{ paper }` → `ReadingStats { seconds, pages_read, last_ms? }` | read |

`workspace.list_papers` takes `{ limit?, offset, collection?, unfiled, tag?, query?, sort: added | opened | title }`; `query` words match title, authors, DOI or file name. `workspace.add_file` takes an optional `source_url` (http/https/mailto only) for files downloaded from the web.

`ProjectInfo { id, name, kind, folder, format, created_ms, papers }`
`Paper { id, file: BlobRef, original_name, original_path?, source_url?, title?, authors, doi?, pages?, metadata_source?, tags, external, added_ms, opened_ms? }` — `external` lists the paper's ids in other programs: `ExternalId { source: "zotero", library, key, citekey? }`.

### Kept offline (plan C3)

| Command | Input → Output | Permission |
|---|---|---|
| `workspace.set_air_gap` | `{ paper? , collection?, on }` → `null` | create |
| `workspace.air_gap` | `{ papers, files, library? }` → `{ air_gapped, papers }` (`papers`: the ids asked about, also those given by a file; a paper, given by id or by its file, or a folder holding it or holding that folder, is kept offline; `library`: anything in the library is) | read |

`Paper.air_gapped` and `Collection.air_gapped` say it (migration 9).

### Supplementary files (plan C7)

| Command | Input → Output | Permission |
|---|---|---|
| `workspace.attach` | `{ paper, path }` → `Attachment` | create |
| `workspace.attachments` | `{ paper? }` → `[Attachment]` (one paper's, or all of them) | read |
| `workspace.detach` | `{ paper, file }` → `null` (the file stays in the store; an attached PDF stays a paper of the library) | create |

`Attachment { paper, file: BlobRef, name, kind: pdf | csv | tsv, as_paper?, added_ms }`.
- A PDF is stored like an added paper (the same paper when it is in the library already); `as_paper` is that paper, so it opens in the Reader and its figures and tables are found. The library shows it under the paper it belongs to.
- CSV and TSV files are kept in the store as they are (`text/csv`, `text/tab-separated-values`); the Reader reads them through `ep://blob`.
- Other files are refused with `unsupported_file` (XLSX needs a reader that is not yet part of the app).
- Attaching the same file to the same paper again changes nothing. Migration 10.
- When a removed paper is deleted, its own attachment rows go with it. A row of another paper whose attached PDF was that paper stays, with no `as_paper`, and its file stays in the store; adding the same file again fills `as_paper` in.
- Event `workspace.attachments_changed` (`{ paper }`).

### Zotero, read only (plan C2)

| Command | Input → Output | Permission |
|---|---|---|
| `workspace.zotero_status` | `null` → `ZoteroStatus { api: on \| off \| not_running, better_bibtex, data_dir? }` | read |
| `workspace.zotero_library` | `ZoteroSource { data_dir? }` → `ZoteroLibrary { from: api \| copy, collections, items }` | read |
| `workspace.zotero_import` | `ZoteroImport { data_dir?, collections }` → `ZoteroImported { added, already, updated, without_pdf, papers }` | create |

- Without `data_dir` the running Zotero 7 is asked through its local API (`http://127.0.0.1:23119/api/users/0/…`; the person turns on *Allow other applications on this computer to communicate with Zotero* in Zotero's Advanced settings). Better BibTeX's citation keys are asked through its JSON-RPC when it answers.
- With `data_dir` (Zotero's data folder, `~/Zotero` by default; `data_dir` in the status when it is there) a **copy** of `zotero.sqlite` (and of `better-bibtex.sqlite`) is read; the live files are never opened. Only the personal library is read.
- Nothing is ever written to Zotero. PDFs are copied into the library like any added file (`original_path` is Zotero's file), so the guarantees below hold; a PDF is never used where it is, since the library keeps every paper by its content and writes annotations as new versions.
- `collections` are Zotero collection keys (empty: everything). Each chosen collection becomes a library folder of the same name (inside the folder of its parent when the parent is chosen too); Zotero tags become tags; title, authors and DOI become the paper's metadata (`metadata_source = "zotero"`) unless the person set them.
- Tests: `EP_ZOTERO_DIR` stands for the usual data folder, and the Reader asks the local API on `EP_ZOTERO_PORT` instead of 23119.
- Importing again is the re-sync: papers already in the library are not added twice (`already`); their Zotero id, tags and folders are brought up to date (`updated` when something changed). Items without a PDF are counted in `without_pdf`.

Error kinds: `no_project_open`, `not_found`, `unsupported_file`, `folder_in_use`, `bad_format`, `exists` (collection name taken), `conflict` (notes changed meanwhile), `io`.

## Events (hub)
- `workspace.opened` (`ProjectInfo`), `workspace.paper_added` (`Paper`), `workspace.paper_changed` (`Paper`), `workspace.notes_changed` (`{ paper, version }`), `workspace.attachments_changed` (`{ paper }`).
- `workspace.folders_changed` (`{ collections, papers }`): folders made, renamed, moved, deleted or kept offline, and the papers that are in other folders than before. A listener renews these and nothing else.

The same facts are appended to the project's event log; opening a project also makes its log the bus's provenance log.

## Uses (contracts only)
- none (Workspace is a base engine, Draft 2.2 §6.3). Metadata comes from `document.metadata`, called by the host.

## Guarantees
1. The original file is never modified (tested: hash before = after).
2. The same content is stored once; adding it again returns the existing paper with `already_present = true`. A removed paper is restored by it (recorded as `workspace.papers_restored`, said with `workspace.paper_added`).
3. A library created, closed and reopened is identical (same `ProjectInfo`, same papers).
4. A folder written by a newer app is refused with `bad_format` and left unchanged.
5. Files are classified by content, never by name.
6. While one program has a library open, another that opens it deletes nothing (`.open.lock` in the folder). A host that only reads (`Workspace::read_only`) writes nothing to the event log.

## Quality
- Conformance suite: `engines/workspace/facade/tests/conformance.rs` (through the bus).

## Changelog
- 0.20.0 (2026-12-28): `ProjectInfo.keys_in_log`: the event log may still hold keys an older version wrote into it. They are taken out when a library is first opened and no other program has it open; when that cannot be done, a host tells the person.
- 0.19.0 (2026-12-27): `AirGap.papers`: the papers asked about, by id, so that the tokens of a service can be counted for them.
- 0.18.0 (2026-12-25): `Paper.year`, `venue` and `looked_up_ms` (migration 11), and `set_paper_metadata` with `year`, `venue` and `looked_up`: a citation needs them, and what a person typed is never overwritten by a source. In `set_paper_metadata` an empty `title` takes the title away and an empty `source` means "not known" (both were kept as empty text before).
- 0.17.0 (2026-12-25): event `workspace.folders_changed`, so that a list of the library is renewed only by what changed; `save_matrix` / `get_matrices`, the cells of the matrix kept with their paper.
- 0.16.0 (2026-12-23): `save_meanings` / `get_meanings` — what a person said a paper's abbreviations stand for, kept with it in `meanings/`.
- 0.15.0 (2026-12-22): `Provenance.chat`, the chat a question or an answer belongs to; adding the file of a removed paper (`add_file`, `attach`, `zotero_import`, `add_to_project`) brings it back; deleting removed papers no longer fails when one has attachments, and waits while another program has the library open; restoring one or several papers both records and publishes `workspace.paper_added`; `ProjectInfo.papers` and `list_tags` leave removed papers out; `air_gap` also knows the earlier versions of a paper's file.
- 0.14.0 (2026-12-14): `save_outline` / `get_outlines` — the AI outline kept with its paper in `outlines/`.
- 0.13.0 (2026-12-13): `add_to_project` — copy papers with their details and tags into another project folder, which is not opened (P1.M7.BRG.1, plan C12).
- 0.12.0 (2026-12-13): supplementary files — `attach`, `attachments`, `detach`, event `attachments_changed`; migration 10 (C7).
- 0.11.0 (2026-12-13): papers and folders kept offline — `set_air_gap`, `air_gap`, `Paper.air_gapped`, `Collection.air_gapped`; migration 9 (C3).
- 0.10.0 (2026-12-13): Zotero, read only — `zotero_status`, `zotero_library`, `zotero_import`; `Paper.external`; migration 8 (C2).
- 0.9.0 (2026-12-11): `notes_version`, to read an earlier version of the notes before restoring it.
- 0.8.0 (2026-12-08): references, chats and provenance kept with the library (M6).
- 0.7.0 (2026-11-25): `save_figures`, `get_figures`.
- 0.6.0 (2026-11-24): `save_digest`, `get_digests`.
- 0.5.0 (2026-11-24): folders inside folders, several papers at once, migration 7.
- 0.4.0 (2026-11-14): paper notes — `get_notes`, `save_notes`, `notes_history`, `restore_notes`; migration 5 (P1.MD.NOTE.1).
- 0.3.0 (2026-11-14): `set_paper_file` and migration 4 (`paper_version`); `Workspace::project_folder` and `store_blob` for the hosts' Document port (P1.M3.PDF.3).
- 0.2.0 (2026-11-13): collections, tags, library search and sort, reading state, bookmarks, reading time, source address (P1.M2.WSP.1–3, SH.7); migrations 2–3.
- 0.1.0 (2026-11-13): first slice (P1.M1.WSP.1–3).
