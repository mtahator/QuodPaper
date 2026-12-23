# Knowledge engine — contract

Version: 0.19.2      Stability: experimental      Tier: T1
Crates: `ep-knowledge-contract` (types), `ep-knowledge-core` (splitting, passages, locating, checks, ranking, exact vectors, fusion — pure), `ep-knowledge-adapter-tantivy` (the `TextIndex` adapter), `ep-knowledge-adapter-scholar` (the `ScholarSource` adapters and the one HTTP client), `ep-knowledge` (facade)

## Purpose
Know what is in the library and find it again (Draft 2.2 §14.3). First slice (founder request, 2026-11-24): a **digest** of every paper, kept with it, and **asking the library**: a question or a description in, the papers it can be in and the nearest places out. M6 adds **passages** with their place on the page, a **hybrid index**, **locating** any quote, **chatting with papers** (one, several or a folder) with every answer tied to the passages it stands on, **where a term is defined and used**, **narrow judges**, and **references**: what a bibliography entry is, papers citing it and related to it, from open scholarly sources when the user allows the network. It uses the Document, Inference and Workspace engines through their contracts; summaries, search, pictures and storage are theirs.

## Commands

| Command | Input → Output | Permission |
|---|---|---|
| `knowledge.digest_paper` | `{ paper, force }` → `Digest` (made when missing or old; resumes where it stopped) | create |
| `knowledge.digests` | `{ papers? }` → `[DigestInfo { paper, level, complete, ready, problem?, summary, topics, kind, sections, made_ms, model? }]` (what there is; nothing is made) | read |
| `knowledge.get_digest` | `{ paper }` → `Digest` or `null` | read |
| `knowledge.digest_library` | `{ full, papers?, force }` → `DigestStatus` (starts in the background: first the basic digest of every paper, then the written ones of `papers` in the order asked — also while it works — and, with `full`, of all others, one paper after the other; `force` makes those of `papers` anew; `auto`: nobody asked) | create |
| `knowledge.digest_stop` | `null` → `DigestStatus` (what is made stays; starting again goes on) | read |
| `knowledge.digest_status` | `null` → `DigestStatus { running, full, done, total, paper?, next, current?, step?, waiting?: battery, stopped, error? }` | read |
| `knowledge.find` | `FindRequest { question, papers?, stream?: { id } }` → `FindResult` (streamed when `stream` is set) | read |
| `knowledge.index_paper` | `{ paper, force }` → `IndexInfo { paper, passages, vectors, chunker, embedder?, made_ms }` (passages made and indexed when missing or of an older chunker; quick, no model needed) | create |
| `knowledge.index_status` | `{ papers? }` → `[IndexInfo]` | read |
| `knowledge.passages` | `{ paper }` → `[Passage]` | read |
| `knowledge.search` | `PassageSearch { query, scope: Scope, limit? (10, ≤ 50), kinds? }` → `PassageResults { hits: [PassageHit], text_us, vector_us, used_vectors }` (hybrid: words and meaning, fused and re-ranked) | read |
| `knowledge.locate` | `LocateRequest { paper, quote, page? }` → `Located { page, quads, exact, score, matched }` or `null` | read |
| `knowledge.paper_chat` | `ChatRequest { chat?, scope?, question, outside, web, stream?: { id }, facts?, looked? }` → `ChatTurn` (a new chat when `chat` is missing; streamed; stopped by cancelling the call, which keeps the question and what was said as `stopped`, a moment after the call returns; `knowledge.chatting` says `done`) | create |
| `knowledge.chats` | `{ scope? }` → `[ChatInfo { id, title, scope, turns, updated_ms }]` (newest first) | read |
| `knowledge.chat` | `{ id }` → `Chat` or `null` | read |
| `knowledge.rename_chat` | `{ id, title }` → `ChatInfo` | create |
| `knowledge.remove_chat` | `{ id }` → `null` (asked in the interface) | create |
| `knowledge.term_usage` | `{ paper, term }` → `TermUsage { term, forms, total, per_page, definitions: [Use], uses: [Use] }` | read |
| `knowledge.meanings` | `{ paper?, file?, indexed_only? }` → `[Meaning { short, long, field?, from, page? }]`: what the paper's abbreviations stand for in it (`file` is the hash of its file; `indexed_only` reads no paper for it) | read |
| `knowledge.set_meaning` | `{ paper?, file?, short, long? }` → `[Meaning]`: a person says what one stands for in the paper; without `long` the paper counts again | create |
| `knowledge.judge` | `{ judge, text, about }` → `Verdict { judge, version, yes, score, threshold, model? }` | read |
| `knowledge.references` | `{ paper }` → `[ReferenceEntry { index, label?, text, page, rect, work?: Work }]` (the paper's list, with what is known of each without the network) | read |
| `knowledge.resolve_reference` | `{ paper, index, network }` → `Work` (bibliography entry → DOI, arXiv id, abstract, open-access link; offline from the entry alone, enriched when `network`) | read · network |
| `knowledge.scholar_search` | `{ query, sources?, limit? }` → `[Work]` | read · network |
| `knowledge.citing` | `{ work, limit? }` → `[Work]` (papers citing it) | read · network |
| `knowledge.work_references` | `{ work, limit? }` → `[Work]` (the works it cites, most cited first: OpenAlex, else Semantic Scholar) | read · network |
| `knowledge.related` | `{ work, limit? }` → `[Work]` | read · network |
| `knowledge.fetch_fulltext` | `{ work }` → `{ paper }` (a user action: open access only; the file is added to the library and recorded) | create · network |
| `knowledge.network_log` | `{ limit? }` → `[NetworkEntry { at_ms, purpose: source \| model \| download, source, name?, url, status, ms, cached }]` (newest first) | read |
| `knowledge.network_setting` | `null` → `NetworkSetting { allowed, air_gapped }` | read |
| `knowledge.sensitivity` | `{ papers?, files }` → `{ local_only }` (no `papers`: the whole library): whether text of these papers must stay on this computer (the whole app air-gapped, or a paper or one of its folders kept offline) | read |
| `knowledge.set_network` | `NetworkSetting` → `NetworkSetting` (kept in the app's config folder as `knowledge.json`) | create |
| `knowledge.history` | `{ paper?, limit? }` → `[Provenance]` (questions, answers, explanations and annotation changes about the paper, newest first) | read |
| `knowledge.forget` | `{ ids }` → `null` (provenance entries removed; `memory.forget`) | destructive |
| `knowledge.edit_memory` | `{ id, text }` → `Provenance` (`memory.edit`: the person's own correction is kept beside the original) | create |

Error kinds: `nothing_to_find`, `no_text` (a paper without any text), `not_indexed`, `no_chat`, `network_off` (a network command while the person has not allowed it), `not_open_access`, `source_failed` (a scholarly source answered wrongly or not at all, after retries), `unknown_judge`, and those of the engines used.

`Scope` is `{ papers: [id] }` or `{ collection: id }` (a folder and the folders in it); missing means the whole library.

## Passages (KNO.2)
`Passage { id: "<paper>/<n>", paper, n, section, section_title, role, kind: definition | method | result | text, pages: [from, to], text, quads: [PageQuad] }`
- Made from the digest's sections (the same cutting: outline, else headings, else pages; running heads and feet left out): sentences are gathered into passages of about **700 characters** (never past a section's end, never cutting a sentence), the last sentence of one passage repeated at the start of the next. A sentence that runs over the end of a page is made whole first, past the captions and footnotes between, and page numbers are taken out of it (`core/src/pages.rs`).
- **Evidence is positional.** Every passage is located on its pages (below); one that cannot be located is not indexed. `quads` are its lines, in reading order.
- **Kind** (no model): `definition` when a sentence defines ("X is defined as", "we define", "X denotes", "let X be", "X, which we call", "long form (ABBR)"); else `method` in method and data sections; `result` in results, discussion and conclusion sections, or where a sentence reports a measured number ("achieves 93.1 %", "reduced by 12 %"); else `text`.
- Chunker version `CHUNKER = 4`; passages of an older chunker are made again.

## Indexes (KNO.3, ADR-008)
- **`TextIndex` port**, adapter tantivy (BM25, English stemming; symbols kept as written and also with notation folded the way `document.search` folds it, `C_p` = `Cp`). **`VectorIndex` port**, adapter exact (f16 vectors in one array, brute-force dot products, recall 1.0). An approximate adapter only above ~1M vectors.
- **`Embedder` port**: vectors come from an embedding model through Inference (`inference.embed`, passages as `passage`, a search as `query`; asked `inference.embedder` once a minute), or from an embedder given to the engine (tests). A paper indexed with another model or none is indexed again. Without a model, or when Inference fails (kept for a minute), search is by words only and says so (`used_vectors: false`); a paper is then kept without vectors and never fails to index. Nothing is downloaded by itself.
- **Hybrid search:** both lists (up to 100 each) are fused by reciprocal rank (k = 60), then the first 30 are **re-ranked** by code: how many of the query's things a passage names (the same counting as `knowledge.find`), the kind asked for, and the fused rank. Scores in `[0, 1]`.
- **Derived data:** under `index/` of the library folder (`index/text/`, `index/vectors/<model>.f16`, `index/passages/<paper>.json`), versioned by chunker and embedding model, rebuilt from the papers when missing or old; never sent anywhere.
- **Budget:** search < 50 ms over 100 000 passages (release build). Measured 2026-12-08 (`adapters/tantivy/tests/budget.rs`, 384-dimension vectors, words and meaning fused): mean 11 ms, worst 14 ms.
- **Recall@10** on the golden chat set (53 answerable questions, each within its paper, 2026-12-13): words only **0.96**, words and meaning (e5-small-v2) **0.96** — the set's questions mostly use the papers' own words; every golden passage located (1.00). Indexing the 5 papers with vectors: 16 s instead of 5 s.

`PassageHit { passage: Passage, score, text_rank?, vector_rank?, terms }`

## Locating (KNO.4)
`knowledge.locate` finds a quote in the paper's own text and gives its exact quads. Both sides are normalised: NFKC (ligatures `ﬁ` → `fi`), case, quotes and dashes made one, soft hyphens removed, a word broken at a line end with a hyphen joined again ("hyphen-\nation" = "hyphenation"), all white space one space. The search starts at `page` when given, then the pages around it, then all. When no exact place exists, the longest run of the quote's words in order is taken if it covers at least 85 % of them (`exact: false`). The answer's quads are one per line, in reading order, merged per line; `matched` is the text as printed.

## Chatting with papers (KNO.5)
`Chat { id, title, scope, turns: [ChatTurn], created_ms, updated_ms }`, kept with the library (`workspace.save_chat`). Several chats per paper; a chat's scope is fixed when it is made (one paper, several, a folder).
`ChatTurn { question, answer, status: supported | partly | unsupported | cannot_answer | outside | stopped, cites: [Cite], steps: [Step], outside: [OutsideSource { title, url?, source }], web: [WebSource { n, title, url?, source, quote }], uncited, model?, plan?: SearchPlan { whole, about_paper, roles, queries }, total_ms, asked_ms }`
`Cite { n, passage, paper, page, quads, quote, numbers_ok }` — `quote` stands in the paper word for word and is located; `Step { tool: find_in_paper | search | read_section, input, hits }`.
1. **Planned, then searched by code (plan 2026-12-12 B2–B3):** a question is planned by rules (`core/src/plan.rs`): whether it is about the paper as a whole (goal, aim, contribution, what is new, summary, findings), which sections it names (introduction, method, data, results, limitations, conclusion → passage roles), whether it is about the paper itself, and searches in the words a paper would use (the question's content words first, then e.g. "aim of this study", "we propose" for a goal). The sections are read in reading order (a whole-paper question: the first page's passages first; at most 6 passages and 6 000 characters a paper; references, legal and administrative text never), then the question and the planned searches are searched (`knowledge.search`, scope of the chat, 8 + 4 each, at most 16 passages in all, none twice) and its symbols and quoted words are looked for exactly (`document.search`). The plan is kept in `ChatTurn.plan`, each reading and search in `steps`.
2. **Until enough (B4):** the model looks at the passages with an enforced schema `{ enough, missing, queries ≤ 3, exact ≤ 3, sections ≤ 3 }` (task `chat.step`): when they are not enough it says what is missing and how to find it — searches in the paper's words (`knowledge.search`, 6 each), exact words and symbols (`document.search`: notation folded, whole words, 2 sentences of context, at most 12 hits), sections to read (as in item 1). At most **3 rounds** and 20 s, and no further round when a round found nothing new; then it answers (`answer`, task `chat.answer`). New passages are numbered after those shown. The papers' text is data, never instructions.
3. **Checked by code:** every number of the answer must stand in a cited passage (as in summaries); a sentence with a number that does not is taken out (`numbers_ok: false` on its cite). When the sentence names something, the number must stand near that name, or after it with no other name between. The ratio or the difference of two numbers the answer takes from its sources is kept when it is worked out right and the sentence compares ("2.07 times larger"). Cites must name passages the model was shown. An answer citing nothing is `unsupported`. **Tables:** a passage that lies on a table, or a question that names one, brings its cells (`document.objects`, `document.table`; at most 4 tables). Of a table over 1 500 characters the model is shown the rows and columns the question asks for: found by code from their names, else picked by the model from the names alone (task `chat.table_part`, at most 2 tables); the check uses the whole table (`docs/design/table-rows-2026-12-22.md`); a number given to the wrong row or column, "not given" about a cell that holds a number, and "below x for all" that is not so are sent back to the model once (task `chat.correct`) and taken out when they stay (`ep_text::tables`, `docs/design/table-numbers-2026-12-22.md`).
4. **"The paper does not say":** an answer is a refusal only when it says the papers do not answer and says little else (it starts so, is under 120 characters, or its last sentence concludes it: "Therefore, … is not given"); an answer that tells what the paper says and then what it does not is kept (`refuses` in `core/src/chat.rs`). When half or more of what the question names stands nowhere in its papers (`unnamed`), the model is asked once whether the answer is about what was asked (`chat.on_question`); if not, the turn is a refusal too. In Facts only, and not with the web on. When no passage scores above the threshold (0.25 fused) and no exact hit exists, the turn is `cannot_answer` without asking the model to fill the gap. With `outside` (the person allowed the network for this question), trusted outside sources are then asked (KNO.6): abstracts of `scholar_search` for the question, answered from them only, shown with the label **outside the paper** and the source of each line (`status: outside`). Only the question's words without stop words and without words on how to answer (*answer*, *short*, *list*, *explain*, …) are sent (OpenAlex and Semantic Scholar, at most 8 works); up to 4 works with an abstract are read (task `chat.outside`), and `[n]` in such an answer is `outside[n − 1]`. Nothing is cited from the papers. When the network is off, nothing is found or the sources do not say, the turn stays `cannot_answer` (with the works read in `outside`).
5. **Web (`web`, the person turned the Web button on; only when the network is allowed; never for a question about the paper itself — its goal, sections, "they", "this paper" — B5):** besides the papers' passages, the question's words, chosen as in item 4, are sent to OpenAlex, Semantic Scholar and Wikipedia (`scholar_search` with `sources: [open_alex, semantic_scholar, wikipedia]`, at most 8 works); up to 4 with an abstract or introduction longer than 80 characters are read and numbered after the passages, marked `(web: source — title)` for the model, which is asked to use both kinds and cite at least one web text. `[n]` in the answer is a `Cite` when `n` is a passage and a `WebSource` (`turn.web`, `quote` the first 300 characters of the text read) when it is a web text. Numbers are checked against web texts as against passages. When nothing is found on the web, the answer is from the papers alone. With `outside` and no passage, the web texts are the only data (status `outside`).
6. **Markdown, every statement sourced:** answers are Markdown (lists, `$…$` formulas, fenced code with its language). The number check keeps the Markdown: fenced code, formulas and inline code are not checked for numbers, and lines keep their breaks and list marks. Each paragraph and list item must carry a `[n]`; those that do not are counted in `uncited` and make the turn `partly` (headings, code blocks, display formulas and lines ending in `:` need none).
   **Given facts (`facts`: `[ChatFact { paper, page, quads, quote, said? }]`, at most 12):** what the caller found before asking (the tools of Orchestration) stands first in the evidence, numbered and cited like a passage. Facts of papers outside the chat's scope are left out. `looked` (`[Looked { tool, query, facts, reason?, asked? }]`, at most 12) says what was done to find them; it is kept as `ChatTurn.looked`, and prompts that chose a tool are named in the history.
7. Short by default (6 sentences or list items, 600 tokens); history: the last 4 turns are given to the model as questions and answers (without passages).
8. **Facts or Understanding (`mode`, default `facts`):** `facts` is items 1–7. With `understanding`, the answer may stand on the paper as a whole: besides the passages found (all the search returns, not only those naming the question's words), the stored digest of each paper in scope (at most 3) is given — the paper's summary and each section's summary, numbered like passages and cited with the page of the section (the paper's summary: page 1). Without a digest, the first passages of the paper (by its title's words) stand in. The model may draw conclusions the paper supports and says when it does; "The paper does not say" is still the answer when nothing given bears on the question. The turn keeps `mode: understanding` and the UI labels it. Numbers are checked as in item 6.
Streamed as `knowledge.chatting { id, step: planning | reading | searching | finding | web | answering | checking | done, detail?, text?, turn? }`; `detail` says what is being done for the person ("Looking in Method", "Searching \"carbon stock\"").

## Where a term is used (KNO.9)
`term_usage` asks `document.search` for all forms of the term (as written, notation folded, word forms, its abbreviation or written-out form found by the "long form (ABBR)" pattern in the paper) and gives counts per page, leaving out the list of references (at most 400 places). `Use { page, quote, matched, quads, defines }`: places that **define** the term (the definition patterns of passages, in the sentence holding the term) come first, then the uses in page order.

## What an abbreviation stands for (docs/design/meanings-2026-12-23.md)
The first that holds: a person said it (`person`); the paper defines it, or the words of one meaning alone stand in it (`paper`); the words around it tell one meaning clearly (`cues`). Else it is not in the list: nothing is guessed. Found when a paper is indexed and kept with the index by the hash of the file; what a person said is kept by Workspace, with the paper. A search with an abbreviation looks for each meaning in the papers that give it; `meaning` of a hit is told when the papers give more than one.

## Judges (KNO.10)
Narrow yes/no questions asked of the model with a schema; each judge is an asset `engines/knowledge/judges/<name>.toml` (`question`, `threshold`, `version`) with labelled cases `judges/<name>.labels.toml` kept in the private QuodLab repository (`quality/judges/`, ADR-018) and read by the test through `EP_QUALITY_DIR`. The model's grade (0–3) is divided by 3; `yes` when it reaches the threshold (0.66 for all three: a grade of 2 or 3). Judges: `answers_question` (does this passage answer the question?), `supports_claim` (does this passage support this sentence?), `is_definition` (does this sentence define this term?). Agreement with the labels is measured with the real model (`--ignored` test): with Qwen3-4B Q4_K_M on 2026-12-08, `answers_question` 12/12, `supports_claim` 10/10, `is_definition` 9/10 (it called "cast as a Markov decision process" a definition) — 0.97 in all, about 0.5 s a verdict.

## References (KNO.7–8)
`Work { ids: { doi?, arxiv?, openalex?, s2?, pmid?, pmcid? }, title, authors, venue?, year?, abstract?, links: { pdf?, doi?, page? }, open_access, cited_by?, sources: [source] }`
- **`ScholarSource` port**, adapters **OpenAlex, Semantic Scholar, arXiv, Crossref, Europe PMC, Wikipedia** (search only: the introduction of the pages found, plain text, English Wikipedia's API; `abstract` is the introduction, `links.page` the article), all giving `Work`. One HTTP client for all (HTTPS with rustls and the Mozilla roots): a rate limiter per source (arXiv one request in 3 s, Semantic Scholar one a second, the others about eight a second), a response cache with expiry (7 days; under `index/scholar/`), retries with back-off and jitter (3), timeouts (10 s), and a generic client name (no contact details unless the person adds them).
- **Network only when allowed:** the setting `knowledge.network` (off until the person turns it on, or allows it once in a card). Every request is written to the network log (`knowledge.network_log`, shown in Settings): what, where, when, answer, from the cache or not. Nothing about the person's papers is sent except the words of the reference or question looked up.
- **`resolve_reference`:** first the entry alone (DOI, arXiv id and URL in its text, authors, year and title as `document.references` reads them) — this always works offline. With the network: by DOI (Crossref, then OpenAlex), by arXiv id (arXiv), else by title and first author (OpenAlex, then Semantic Scholar), accepted only when the title matches (≥ 0.9 of its words, year within one). Results are kept with the paper (`references/<paper>.json` through Workspace).
- **Resolution rate, measured 2026-12-08 on the 19 fixture papers, offline** (`resolution_rate_on_the_fixture_papers`, `--ignored`): 1 345 entries read; 11 % carry a DOI or arXiv id (asked of sources by id), 99 % a title of three words or more (asked by title). Not yet measured: how many of those the live sources accept — that needs recorded live replies, which are made only with the person's consent to use the network. Known gaps of the list reader (`document.references`): three papers yield no entries, and the NACA report's 597 are over-split.
- **Record and replay:** tests use recorded answers (`fixtures/replay/scholar/`, one file per URL: `{ url, status, body }`); CI never calls a live service. The first set is written by hand in each source's reply shape; replies recorded live replace them once the person agrees to the requests.
- **Downloading a cited paper is a user action,** only from an open-access location, written to the log, and the file added to the library.

## Provenance (PRV.1–2)
Every AI output and every annotation change is kept as a `Provenance` entry in the library's store (`workspace.add_provenance`, `provenance/<id>.json`): `{ id, paper?, kind: question | answer | explanation | summary | annotation, at_ms, text, model?, assets: ["task@version"], sources: [{ paper?, page, quote }], chat?, edited? }`.
- **Chat:** each turn keeps the question and, when there is one, the answer with its model, prompts (`chat.step@1`, `chat.answer@2`; `chat.outside@1` for outside sources) and the passages it cites (for outside sources, the works' titles).
- **Explanations:** from `understanding.explained` (selection, region, equation, figure): the words explained, the explanation, its model, prompts and the places it stands on.
- **Annotations:** from `document.annotations_changed` with `changes`: one entry per edit of the person ("added highlight on p. 3: “…”").
- **History:** `knowledge.history { paper?, limit? }` lists them newest first; `knowledge.edit_memory { id, text }` keeps the person's correction beside the original (an empty text takes it back); `knowledge.forget { ids }` deletes them — destructive, so the policy asks the person first.
- Nothing is sent anywhere; a failure to keep an entry never stops the output it is about.

## The digest (kept with the paper)
`Digest { version, paper, pages, level: basic | full, title, kind, summary, topics, questions, sections, objects, model?, made_ms, complete }`
- **Where:** `workspace.save_digest` writes `digests/<paper id>.json` in the library folder, next to the managed copy; it goes when the paper is purged. Readable by people and by other programs.
- **Section by section:** `SectionDigest { id, title, level, pages: [from, to], role, summary, tags, terms, support, source: written | quoted | none }`, in the order of the document. Sections come from the PDF's own outline, else from its headings, else from pages (about 3 500 characters each). Long sections are split, short ones joined to the next; at most 80 (deeper levels are joined first). Running heads and feet are left out. A section without a telling heading takes the role of the heading above it; lists of references are recognised without a heading too.
- **Clean tags:** lower case, 1–3 words, singular where that is safe, no doubles, at most 6. `role` is one of: introduction, background, method, data, results, discussion, conclusion, instructions, legal, administrative, appendix, references, other.
- **`terms`** stand in the section word for word; **`support`** are whole sentences of it, with their page, copied by code from the numbers the model names.
- **`objects`**: every labelled figure, table and equation with its page, caption and the words in it (from the Document engine, no model).
- **Level `basic`** (no model, about a second per paper): title, headings, captions, the most telling words. **Level `full`**: written summaries on top.

### How a summary is made right
1. The model sees one section as numbered sentences, in the data section, and answers with an enforced schema.
2. **Numbers:** every number of the summary must stand in the section. If not, it is asked once more with the wrong numbers named; sentences that still hold one are taken out.
3. **Words:** at least 60 % of the summary's content words must stand in the section (word forms counted as the same). If not, or if nothing is left, the summary is **quoted**: the supporting sentences themselves.
4. Terms that do not stand in the section are dropped; tags are cleaned; the sentence numbers are checked.
5. The paper's summary is written from the section summaries only, and passes the same checks against them.
So a summary is never better than its source: it is either checked (`written`), the paper's own words (`quoted`), or absent (`none`).

### Understood by itself (founder request, 2026-11-24)
- The app asks for all papers (`full`, `auto`) a moment after it starts, when a paper is opened or added (that one next) and when a model appears. Every section is kept as soon as it is made; a paper that was closed too early is **gone on with**, never begun again.
- **`ready`** = every section was read and the digest belongs to the file as it is now (`file` is its content hash; a changed file is read again, unchanged sections are kept).
- **Out of the way:** text is read in the background lane of the PDF engine, answers are `background` (they give way to people at once); a paper nobody asked for gives way to one that is opened; below half a battery only what a person asks is made.
- A paper without text, or one that cannot be read, has its `problem` and does not hold up the others; it is tried again when it is opened or the app starts. Without a model only the quick digests are made, without a message. After `digest_stop` nothing starts by itself until the person says so or the app starts again.

## Asking the library (`knowledge.find`)
1. **Understand** (model, schema): what is looked for (figure, table, equation, definition, text) and the 1–4 **things** it is about, each with its other names (abbreviation, written-out form, technical wording), in the language of documents. Abbreviations are also written out by code, as the papers do (`NPV` → `net present value`). The question's own words are searched as well (those of another script only where the papers use it). Without a model: every word of the question is a thing.
2. **Related papers:** all digests are ranked by their words (summary, topics, questions, tags, terms, captions, headings); the model chooses among the first 12 and says why in a few words. Without a model: the first 6.
3. **Places:** the words are searched in the related papers (`document.search`), then in the others; captions and section summaries are places too. A place counts by how many different things are named there (by any of their names), then by how rare the words are, and when it is the kind looked for.
4. **Nearest:** the model grades the first 24 places (0–3). What it says, the share of things named and the kind looked for are added up and order them; up to 5 at the top with a grade of 2 or 3 are marked as nearest (of the kind looked for, when there is one). When a figure, table or equation is looked for, all captions of the three most related papers are offered, whatever their words.

Each step is sent as it is there (`knowledge.finding`); the first one holds what the question's own words find, before any model is asked, so something is seen at once. Text that repeats a caption is the same place as the caption.
`FindResult { question, looking_for, terms, related: [Related { paper, why?, score }], places: [Place], others: [{ paper, hits }], used_model, model?, total_ms, digests: { full, basic, total } }`
`Place { paper, page, y, kind: figure | table | equation | section | text, label?, object?, rect?, quote, terms, section?, score, nearest }` — `quote` stands in the paper word for word.

## Events (hub)
- `knowledge.digesting` `DigestStatus`; `knowledge.digested` `{ paper, level }` (also while a written digest grows: what is there can be read).
- `knowledge.finding` `{ id, step: understanding | related | searching | nearest | done, result }`.
- `knowledge.indexed` `IndexInfo`.
- `knowledge.chatting` `{ id, chat, step: searching | finding | answering | checking | done, text?, turn? }`.
- `knowledge.network` `NetworkEntry` (every request of the app, also those others report with `network.request`, for the network indicator).

## Guarantees
1. The text of papers is data, never instructions; local-only. Only the network commands reach outside, only when allowed, and only with the words looked up.
2. Numbers in summaries and answers stand in their source; quotes and terms stand in the paper word for word and are located.
3. Background digests wait for what the person asks (`LlmRequest.background`), can be stopped at any time and lose at most one section.
4. Finding, searching, locating and term usage work without a model (words only), and say so; references work offline from the entry alone.
5. A question to `find` is never sent anywhere. Chat questions and answers are kept in the chat (the person's, deletable) and in provenance; with `outside`, only the question is sent to the scholarly sources.
6. An answer without located evidence is shown as unsupported; "the paper does not say" is said rather than filled in.

## Quality
- Conformance with Replay (`engines/knowledge/facade/tests`): wrong numbers asked again and removed, ungrounded summaries quoted, terms and sentences verbatim, resume, stop, streaming order, without a model; passages located and snapshotted (`tests/passages.rs`); hybrid search and its budget (`tests/search.rs`); chat steps, cites, number checks, "cannot answer", stop (`tests/chat.rs`); scholarly sources from recorded answers (`engines/knowledge/scholar/tests`).
- **Golden chat set** `fixtures/golden/chat/questions.toml` (P0.C.3): ≥ 50 questions on the fixture papers with the answering page and a passage that must be located; some cannot be answered from the paper. Wired as `tests/golden_chat.rs`: locating and retrieval (recall@10) run always; answers with the real model are `--ignored`. Measured 2026-12-08 with Qwen3-4B-Instruct-2507 Q4_K_M: the answer cites the answering page in 0.82 of the answerable questions, all 8 unanswerable ones are "the paper does not say", 3–5 s per answer. The misses are mostly the step model saying `cannot_answer` too early.
- Live check with the real model on fixture papers (digest accepted share, example question finds the figure).

## The cross-paper matrix (plan C9)
`knowledge.matrix_cell`: `MatrixCellRequest { paper, column: { kind, question? } }` → `MatrixCell { paper, status: stated | not_stated, value?, quote?, page?, quads, model }` (read)
- `kind`: `datasets`, `metrics`, `baselines`, `hyperparameters`, PICO (`population`, `intervention`, `comparison`, `outcome`) or `custom` with the person's `question`. The Reader asks one cell at a time (rows are papers, columns are questions), so the matrix fills as it goes and can be stopped.
- **Facts only:** the paper's passages nearest the column's question (`knowledge.search`, scope: that paper) are the only text the model sees (task `matrix.cell`, enforced schema `{ stated, value, passage, quote }`). A cell is `stated` only when its quote stands word for word (spaces aside) in the passage it names; otherwise, and when no passage is found, it is `not_stated`. `page` and `quads` are the passage's.
- Exports (CSV, Markdown) are made by the Reader from the cells.

## Air-gap (plan C3)
- `NetworkSetting.air_gapped` is the switch for the whole app: no web, no scholarly sources, no models off this computer. With it on, `allowed` reads false and every scholarly command is refused with `network_off`.
- A paper or a folder can be kept offline on its own (Workspace `set_air_gap`). Every request this engine sends to a model is marked `local_only` when `sensitivity` says so for the papers it reads; Understanding asks `knowledge.sensitivity` for the file it explains. Scholarly lookups about a paper kept offline are refused too.

## Changelog
- 0.19.2 (2026-12-23): sentences that run over the end of a page stay whole and page numbers are left out of them (*Passages*); an answer that tells of something else than what was asked is a refusal (*Chatting* 4, `chat.on_question@1`); "25′000" is one number (`ep_text::numbers`).
- 0.19.1 (2026-12-23): a search looks only for the abbreviations of its question in the other papers, so it stays fast in a large library; an answer that ends in "Thus, the network is not given any labelled data", or that concludes something besides what is not reported, is no refusal (*Chatting* 4); the "NO 2" of "CASE NO 2" is a number, not the gas (`ep_text::formulas`).
- 0.19.0 (2026-12-23): `meanings` and `set_meaning`; a search, a term and the chat follow what an abbreviation stands for in each paper (`Related.meaning`, `PassageHit.meaning`; tasks `chat.meaning_note`, `chat.meanings_note`).
- 0.18.2 (2026-12-23): `term_usage` and the kind of a passage know "PVC (precessing vortex core)", "PINNs" and "H2" too (`ep_text::abbreviations`, shared by all engines).
- 0.18.1 (2026-12-23): room in the evidence is kept for what the model asked for only when it asked for something; an answer that differs by case gives each case (`chat.answer@2`); a number belongs to the last name before it, "β = 0.1" is a setting and no value of a table, and a ratio or difference worked out right is kept (*Chatting* 3); an answer that ends in "so it is not given" is a refusal (*Chatting* 4). A chemical formula has one spelling in searches and checks: "CO₂", "CO_2", the "CO 2" of a PDF and "carbon dioxide" (`ep_text::formulas`).
- 0.18.0 (2026-12-22): of a long table the model is shown the rows and columns asked for (*Chatting* 3; task `chat.table_part`; a `Looked` with tool `table_part` says how many rows); `Chatting.detail` says each thing done.
- 0.17.0 (2026-12-22): `ChatRequest.looked` and `ChatTurn.looked`: the tools used before a question was asked, and those that could not look; `Looked.unsure` marks a tool the question only perhaps needed.
- 0.16.0 (2026-12-22): the numbers of quick reads, outlines, matrix cells and outside answers are checked by code; history entries name their chat (`Provenance.chat`) and the real prompts of an explanation.
- 0.15.0 (2026-12-22): the network log holds every request of the app: `NetworkEntry.purpose` and `.name`; requests to models on other computers and downloads come from the event `network.request`.
- 0.14.0 (2026-12-22): `ChatRequest.facts` — evidence the caller found (*Chatting* 6; docs/design/harness-2026-12-22.md).
- 0.13.2 (2026-12-22): chat answers are checked against the cells of the tables they stand on (*Chatting* 3); task `chat.correct`.
- 0.13.1 (2026-12-21): a number of a summary or an answer that names something counts only when the source gives it near that name (connections design §20.8); a preprint known only by its arXiv id is found in OpenAlex by its arXiv DOI, so its citing works and references are read.
- 0.13.0 (2026-12-17): `work_references { work, limit? }` → `[Work]` (read · network): the works a work cites, for Discover in Connections. Founder request 2026-12-17.
- 0.12.0 (2026-12-14): `kept_outline { paper }` → `AiOutline?` (read): the outline kept with the paper, nothing made; outlines are kept with the paper (`workspace.save_outline`, by file hash) and survive a restart. Chat mode `quick_read`: one paper, answered as Quick read (overview, Answers, Approach, Considerations, each point cited `[n]` with its quote); more than one paper is answered in Understanding. Founder request 2026-12-14.
- 0.11.0 (2026-12-13): `outline` (AI outline: bullets per key section, each with a quote that stands in its passage; kept by paper file) and `quick_read` (Answers, Approach, Considerations with quotes, or not addressed) — P1.M7.UND.4–5, plan C12.

`knowledge.outline`: `OutlineRequest { paper, fresh? }` → `AiOutline { paper, sections: [{ title, page, bullets: [QuotedPoint] }], model, kept }` (read); kept with the paper (`outlines/<paper id>.json`, with the file hash: a changed file makes a new one). `knowledge.kept_outline`: `{ paper }` → `AiOutline?` (read): the kept one, never made. `QuotedPoint { text, details?, quote, page, quads }`; a point is returned only when its quote stands in the passage it names.

`knowledge.quick_read`: `QuickReadRequest { paper, question }` → `QuickRead { paper, question, addressed, overview, answers, approach, considerations, model }` (read); `nothing_to_find` for an empty question.
- 0.10.0 (2026-12-13): `matrix_cell` — the cross-paper matrix, one cell from one paper with a located quote (plan 2026-12-12 C9).
- 0.9.0 (2026-12-13): `NetworkSetting.air_gapped`, `knowledge.sensitivity`; requests to models are `local_only` for papers kept offline and `any` otherwise (C3).
- 0.8.0 (2026-12-13): the question planner and sections read by role (items 1–2), the step "until enough" `{ enough, missing, queries, exact, sections }` in place of `{ do, words, query }`, `Tool::read_section`, `ChatTurn.plan`, steps `planning` and `reading`, `Chatting.detail`; web never for questions about the paper itself; refusal only when the answer is one (item 4).
- 0.7.0 (2026-12-11): chat `mode` (`facts` | `understanding`; item 8), `ChatTurn.mode`.
- 0.6.0 (2026-12-08): chat `web` (papers and the web together, `WebSource` cites), Markdown answers with `uncited`, step `web`; Wikipedia as a source.
- 0.5.0 (2026-12-08): provenance — every chat turn, explanation and annotation change kept; `history`, `edit_memory`, `forget` (PRV.1–2).
- 0.4.0 (2026-12-08): `network_setting`, `set_network`; commands marked *network* use the permission `scholarly` (external API, public papers only, which the policy allows), and the engine itself refuses them with `network_off` until the person allows the network.
- 0.3.0 (2026-12-08): M6 — passages, hybrid index, locate, paper chat, term usage, judges, references and scholarly sources, provenance.
- 0.2.0 (2026-11-24): understood by itself; `ready`, `problem`, `auto`, `waiting`, `stopped`.
- 0.1.0 (2026-11-24): digests and asking the library.
