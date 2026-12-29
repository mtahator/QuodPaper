# Connections engine — contract

Version: 0.14.0      Stability: experimental      Tier: T1
Crates: `ep-connections-contract` (types), `ep-connections-core` (pure: names, paper profiles, the method registry, equation signatures, channels and fusion, method cards, explanations, the source ladder, ports and their fakes), `ep-connections-adapter-store` (the engine's tables and the pack folder), `ep-connections-adapter-pack` (writes and reads one pack; `Library`, the installed packs), `ep-connections` (facade)
Design: `docs/design/connections-2026-12-16.md` · Plan: `docs/design/plan-2026-12-12-m6-m8.md` §8b (Stage E)

## Purpose
Typed, explained connections between papers: the same equation (also after a reduction), the same
method under other names, the same problem, data or sources. Every edge has a type, a one-sentence
explanation and quotes on both sides that exist word for word (design §10).

## Place
Above Document, Understanding, Knowledge, Inference and Workspace in the engine order
(`cargo xtask arch-check`): it may use their contracts over the bus, and none of them may use it.
All network access goes through the Knowledge engine's scholar client (design §4.1).

## Ports (core) and their adapters
| Port | What | Fake (core) | Real |
|---|---|---|---|
| `Tables` | the engine's tables: edges, evidence, method nodes, names, relations, method uses, profiles, profile data, memos (cards, explanations, sources) | `fake::MemoryTables` | `ep-connections-adapter-store::StoreTables` (SQLite, `ep-store` migrations 1–2), in `<project>/connections/connections.sqlite` |
| `PackShelf` | the installed knowledge packs: list, pages, links, nearest paragraphs, install, remove | `fake::FixedPacks` | `ep-connections-adapter-pack::Library` (one checked pack per folder, in the app's `packs` folder); `ep-connections-adapter-store::PackFolder` (manifests only) |

Both adapters pass the same conformance suite (`ep_connections_core::conformance`), and so does
the fake.

## Commands

| Command | Input → Output | Permission | Since |
|---|---|---|---|
| `connections.status` | `StatusQuery { papers? }` → `Status { profiled, edges, nodes, packs }` | read | 0.1.0 |
| `connections.graph` | `GraphQuery { papers?, kinds?, min_confidence? }` → `Graph { papers, edges }` | read | 0.1.0 |
| `connections.related` | `RelatedQuery { paper, limit? }` → `[Edge]`, the strongest first (limit 10 by default, at most 100) | read | 0.1.0 |
| `connections.edge` | `EdgeQuery { id }` → `Edge` with its evidence | read | 0.1.0 |
| `connections.methods` | `MethodsQuery { paper }` → `[MethodUse { node, name_here, page, quote }]` | read | 0.1.0 |
| `connections.method` | `MethodQuery { node }` → `MethodNode { id, name, names, relations, papers }` | read | 0.1.0 |
| `connections.packs` | `null` → `[PackInfo { id, name, version, pages, paragraphs, bytes }]` | read | 0.1.0 |
| `connections.profile_paper` | `ProfileRequest { paper, force }` → `ProfileInfo { paper, version, paragraphs, vectors, embedder?, equations, proven, enhanced, edited, confirmed, left_out, mentions, made_ms }`; then the connections are made again | create | 0.3.0 |
| `connections.profile_library` | `ProfileLibrary { papers?, force }` → `[ProfileInfo]`, every paper of the open library (or those given), then the connections once | create | 0.3.0 |
| `connections.pack_near` | `PackNearQuery { paper, limit? }` → `[PackNear { pack, title, url, paragraph, score, from, page }]`: pack pages nearest the paper's own paragraphs (same embedding model only) | read | 0.3.0 |
| `connections.pack_install` | `PackInstall { folder }` → `PackInfo`: the pack is checked, then copied in | create | 0.3.0 |
| `connections.pack_remove` | `PackRemove { id }` → `null` | destructive | 0.3.0 |
| `connections.trace` | `TraceRequest { paper, mention }` → `[SourceRead { mention, entry, title, doi?, year?, abstract?, kept, why, names }]`: up to 3 cited works of the sentences naming the method, read through Knowledge (abstracts only) | scholarly | 0.3.0 |
| `connections.sources` | `SourcesQuery { paper }` → `[SourceRead]` already read for the paper | read | 0.3.0 |
| `connections.card` | `CardRequest { of: paper \| page, force }` → `MethodCard { of, lines: [CardLine { field, value, quote, alternatives }], dropped, model, prompt }` | create | 0.3.0 |
| `connections.explain` | `ExplainRequest { id, force }` → `Edge` with its `explanation`, kept only when every quote it rests on is the edge's own | create | 0.3.0 |
| `connections.map` | `MapQuery { papers? }` → `LibraryMap { papers: [MapPaper { paper, at, flat, field?, placed_by_meaning }], edges: [Edge], fields: [MapField { name, named_by, papers, centre, radius }], marks: [MapMark { kind: method \| equation, id, name, names, uses: [MarkUse { paper, as_written, page, quote }], at }], not_profiled, proven, enhanced, edited, confirmed, left_out }`: the papers asked (else every profiled paper) placed in 3D by what they are about (the words of their titles and openings; meaning when a paper has no words), with the edges between them, fields cut where they are most apart and named by a method their papers present, an equation, their titles' words or their openings' phrases, and the shared methods and equations that join fields first (design §17) | read | 0.4.0 |
| `connections.discover` | `DiscoverRequest { paper, levels (1–3), per_work (5–20), again, kept_only }` → `Discovery { paper, levels, per_work, works: [DiscoveredWork { work, level, reached: start \| reference \| citing, via?, at, flat, cluster?, in_library?, embedded, kind: simulation \| experimental \| theoretical \| review \| field \| data \| other, similarity }], links: [CiteLink { from, to }], near: [NearLink { a, b, similarity }], pool, bibliography, clusters: [DiscoverCluster { name, works, centre, radius }], made_ms, capped }`: the paper's own bibliography, its references and citing works, levels deep, read through Knowledge and embedded; the 60 works most alike to the paper are kept, linked to their nearest and laid out in 3D (design §18, §18.7) | scholarly | 0.4.0 |
| `connections.discover_more` | `DiscoverMore { paper, levels, per_work, from, more_levels (1–3), more_per_work (5–20) }` → `Discovery`: walks from the kept walk's work `from` and adds every work found to it, none taken away; that work is marked `expanded`; `not_found` when no walk is kept for that choice (design §18.9) | scholarly | 0.6.0 |
| `connections.discover_links` | `DiscoverLinksQuery { paper, levels, per_work }` → `LinkTopics { links: [LinkTopic { a, b, cites, topic?, kind?: method \| equation \| phrase, a_name?, b_name?, relation?, shared_refs }], topics: [TopicCount { name, links, kind? }] }`: what each citation and link of meaning of the kept walk is about: a method or an equation both works name (each work's own name where they differ; for two related methods how `a`'s stands to `b`'s), else the phrase both use and few others do, never a journal's name; `shared_refs` counts the works of the walk both cite; asks no source (design §18.9, §19.5) | read | 0.6.0 |
| `connections.enhancing` | `null` → `Enhancing { state: none \| off \| ask \| working \| rests, equations, papers, tokens, model, service, here, to_be_tried, limit, at_limit, done, proven, stopped? }`: how far correcting equations by itself is, or what the person is to be asked first | read |

Types:
- `Edge { id, a, b, kind: EdgeKind, confidence (0–1), channels: [ChannelScore { channel, score }], explanation?, evidence: [Evidence { side: a | b | node, source: paper | pack | source, paper?, page?, quote }] }`. `a` and `b` are paper ids; `a < b` is not promised.
- `EdgeKind`: `same_equation`, `same_method_other_names`, `same_method`, `special_case`, `method_applied_to_problem`, `same_problem`, `cross_field_analogy`, `shared_data`, `shared_source`, `related` (design §10.3).
- `Channel`: `equation`, `method`, `meaning`, `abstract`, `words`, `quantities`, `data`, `sources` (design §10.1).
- `MethodNode.names: [NodeName { name, field?, seen_in? }]`; `relations: [NodeRelation { relation, node }]` with `Relation`: `equivalent`, `special_case_of`, `generalisation_of`, `variant_of`, `same_family` (design §7).

Guarantees:
- `related` and `graph` return edges in order of confidence, highest first; ties by edge id. Edges below `min_confidence` or of other `kinds` are left out; `graph.papers` lists every paper with an edge kept.
- With no profiles and no packs everything answers empty (no error): the engine works before E3 fills it.
- `evidence` quotes are sentences of the papers' own text (or pack paragraphs); an explanation names quotes by number and is dropped when one is not the edge's.
- A method card line is kept only when its quote, of three words or more, is found word for word in the section it was made from (`ep_text::quote`: capitals, spacing, ligatures, words broken at a line end, the shape of quotes and punctuation aside; letters, digits and meaningful signs count); the others are counted in `dropped`.
- **Used or only named:** `Mention.usage` is `used`, `mentioned` or `unclear`, by the words of the sentences ("we use …" against "others used …", "unlike …") and, where a digest was written with a model, by what it says of the methods of a section, each kept only with a sentence found in the paper. When the two do not agree it is `unclear`. A method joins two papers when both use it. Named only in one of them, it joins nothing. Where it is not certain the reason counts less, `Shared.unsure` says so, and it gives by itself no link above 0.5. The digest is read, no question of its own is asked; answers kept from before 0.14.0 still count.
- A model's answer (a card, an explanation) is kept by the text, the prompt version and the choice of models (`inference.models`: where they run, the first local model, the server route); another choice asks again, and with no model the last answer stays. Embedding models are the same when their file names are, whatever the path or extension, everywhere vectors are compared.
- Profiles and memos are kept per project; a profile made by an older `PROFILE_VERSION` or with another embedding model is made again (while no embedding model is found, kept profiles and their vectors stay). Profiling sends nothing outside the computer; `trace` asks only when the person allows the network (`network_off` otherwise), and a model is asked only through Inference with the papers' sensitivity (local only by default).
- Every relation of a method node names a node that `connections.method` answers.
- `map` places are inside the unit ball and the same for the same papers and edges; a field has two papers or more; a mark is shared by two papers or more (at most 16); an edge is drawn only when both its papers are on the map; papers asked that have no profile are listed in `not_profiled`, not placed.
- **Names by a model:** when a map is opened and a service may read its papers, the groups without a name of its own are asked about (`topic` prompt: the openings of the three papers nearest the centre, the names of up to four groups beside it, about 1,000 tokens), after `knowledge.may_read`, not while papers are being read, and never on this computer by itself. A name is kept only when all its telling words stand in the group's papers and no group beside it has it; `about` only when most of its words and all its numbers do. `named_by` is `model` then. What was answered, also no name, is kept while the group has the same papers. The model never changes which papers are in a group. Event `connections.named {}`: ask for the map again.
- A map that was made is kept (the last four asked for) and read when asked again, also after a restart. It is made anew when anything it is made of is another: the papers asked, the papers in the library (added, removed, restored), a profile, a link or its explanation, the installed packs, `PROFILE_VERSION`, `FUSE_VERSION`, `MAP_VERSION`; one overtaken by a change while it was made is given but not kept. Another library has its own.
- `discover` asks the network only when the person allows it (`network_off` before anything is asked); the paper's own bibliography is read first (at most 60 entries), matched as a whole with what the sources say the paper cites (`knowledge.match_references`) and only the rest looked up one by one, at most four questions side by side and one at a time after a source asked to wait; whoever answers first, the walk is the same. Stopped, it ends at once; what was looked up is kept, so asked again it goes on from there. So a paper with no DOI and no source entry is walked from its bibliography; it walks no more levels than asked, takes at most `per_work` references and citing works from each work, keeps one record per work (by DOI, arXiv id, OpenAlex id, else title) and at most 200 works (`capped`). A walk is kept per paper, levels and count; asked again it is read, not walked (`again` walks anew; `kept_only` asks nothing and answers the newest kept walk, else `not_found`). Works that are papers of the library are marked by DOI or title. Of the works read (`pool`) the 60 most alike to the paper are kept, most alike first after the paper; each is linked to at most 3 of its nearest when their similarity is 0.35 or more (`near`); `links` are the citations among the kept. `kind` comes from the title and abstract (and the meaning, with a model).
- Ahead (`prepare_ahead`, run by the Reader): each paper of the library that has a profile and no kept walk is walked from, one level and 10 works from each, and `discover_links` kept with the walk. One paper after the other, when no paper is read or profiled; only where scholarly sources are allowed, an embedding model is there and the battery is not low; never for a paper kept offline. A walk the person asks for goes first; asked for the paper being walked from, it waits for that walk, which is not made twice. A walk is not kept when a source asked to wait or more than half of the questions failed; three such in a row end it until the app starts again. A paper no source knows and without a readable bibliography is left alone for 30 days.
- At most one task profiles a paper at a time; papers answered on this computer (a local model, a paper kept offline) are profiled one after the other. An explanation is stored only on a link whose kind and evidence are still those it was asked about.
- Equations by itself (`prepare_ahead`; ADR-020): behind the map, a model corrects equations that are not proven, at most 3 of a paper, those the text names most first. Only a model that is good enough for connections (`keeps_meaning`), or one that is still to be tried, only after `inference.choose { enhance: true }`, never for a paper kept offline on a service, and only while the paper has room for one more (about 11,200 tokens). One after the other; three failures in a row end the round. A result that is not proven is used too, and is said to be not proven. Event: `connections.enhancing` with the same content as the command.
- Events: `connections.profiling { done, total, paper? }` while a library is read (`paper`: the one just done), `connections.changed {}` when the edges were made again, `connections.discovering { paper, level, read, works, found: [{ title, authors, year? }], done? }` during a walk (`found`: the works that are new since the last one, in the order they were found).

Error kinds: `not_found` (no edge, node, paper or mention), `bad_input` (a limit of 0, a confidence outside 0–1), `store` (the tables or the pack folder could not be read), `no_project` (no library open), `no_profile` (the paper was not profiled yet), `no_pack` (no such pack, or a folder that is not a valid pack), `no_model` (no language model for a card or an explanation), `network_off` (sources not allowed), `source_failed` (a source could not be read) (design §11.1, §16).

On the buses of the Reader and the CLI (`ep call connections.…`); the window may call every
command (`allowed-commands.json`).

## Equation signatures (core, E2)
`ep_connections_core::signature::sign(latex)` turns an equation (LaTeX, or the Unicode signs a
PDF gives: `∂`, `∇`, `Δ`, `²`) into a `Signature` (design §5):
- `normal`: the normal form without names or constants, as text, e.g. `Dt(f) - c*Lap(f) + s = 0`.
  The unknown is `f` (`g`, `h` for a second and third: the one with a time derivative first, then
  the one under the highest operator); coordinates are what it is differentiated by; every other
  symbol is a constant. Constants fold to `c`, the first term has none and is positive, terms
  without the unknown are one source `s`, `i` stays `I`.
- `hash`: FNV-1a (64 bits, hex) of `normal`, stable across builds, for an index lookup.
- `class`: order, linear, type (elliptic, parabolic, hyperbolic, none), transient, dimensions
  written out.
- `family`: Laplace, Poisson, Helmholtz, diffusion (heat), wave, advection–diffusion, Burgers,
  Navier–Stokes, Stokes, Schrödinger, ODE initial value problem, eigenproblem, linear system,
  least squares, or unknown.
- `reduced`: the forms reached by the special cases that apply — steady (no time derivative), no
  source (`s = 0`), no zeroth-order term (`k = 0`, in space only) — alone and together, each with
  its family and the cases taken.

`compare(a, b)` says how two equations match: `Exact` (same hash), `Reduced { a, b }` (the
fewest special cases that give one form, named for the explanation) or `Family`; `None` when they
do not. `distance(a, b)` is the tree edit distance of the normal forms over the larger tree (0–1).

Table of operator forms: version 1 (`signature::TABLE_VERSION`); a change rebuilds the signatures
only. Not in version 1: boundary conditions near the equation (with E3, from the text around it),
integrals and sums (`\int`, `\sum`: refused as not understood), primes (`u'`), the Maxwell,
elasticity and Fredholm families, and `∂T/∂t` written with a slash.

## Knowledge packs (format 1)
A pack is one read-only folder (design §9.1, §9.8); the types are in `ep_connections_contract::pack`.

| File | Holds |
|---|---|
| `manifest.toml` | `PackManifest { format, id, name, version, scope, pages, paragraphs, formulas, links, built_at, source, embedder, dims, signature_table, licence, attribution, files }`; `files` maps every other file to its SHA-256 |
| `pages.jsonl` | `PackPage { title, page_id, revision, url, wikidata?, sections: [PackSection { title, level, role, kept }], redirects, aliases, reason }` |
| `paragraphs.jsonl` | `PackParagraph { page, section, order, text }`; line *n* is vector *n* |
| `vectors.f16` | one vector of `dims` per paragraph, unit length, f16 little endian |
| `formulas.jsonl` | `PackFormula { page, section, latex, normal?, hash?, family? }` (signatures of §5) |
| `links.jsonl` | `PackLink { from, to, to_page?, relation?, sentence? }`; a relation always comes with its sentence, word for word |

Section roles: `lead`, `formulation`, `algorithm`, `uses`, `relations`, `other`, `skipped`.

Promises:
- The manifest is written last, after every other file; a pack opens only when every hash
  matches and the counts are the manifest's. A newer `format` is refused, never guessed.
- `Pack::nearest(query, k)` is exact (cosine over every vector), nearest first, ties by index.
- `ep_connections_core::pack::cut(wikitext, min_chars)` is pure: the builder and the personal
  pack (§9.4) cut pages the same way. Paragraphs are prose only (no lists, tables, captions,
  templates or references), at least `min_chars` long, from sections not skipped.

Packs are built by `cargo xtask wiki-pack` (design §9.8); only its `select --network` step
downloads.

## Changelog
- 0.14.0 (2026-12-29) — `Usage`, `Mention.usage`, `Shared.unsure`, `Profile.said`, `MapField.about`, event `connections.named`: a group of the map can have a name and a line by a model. A method joins papers that use it, not papers that name it. The methods a model reads come with the digest (`knowledge.get_digest`); the question about a paper's own methods is gone. A paper is prepared once more when its digest is complete.
- 0.13.0 (2026-12-28) — equations the person confirmed join papers like the edited ones, but not of a `doubtful` box. `confirmed` in `Evidence`, `Shared`, `ProfileInfo` and `LibraryMap`.
- 0.12.0 (2026-12-27) — `connections.enhancing`: a model corrects equations behind the map (ADR-020). Proven equations, those a model has looked at and those the person edited (plan of 0.3.1, phase 2): a profile keeps the display formulas `document.known_equations` calls *sure*, those that are `edited`, and those with `looked_by` that are not `doubtful`; never one that is `undrawn`. It counts them and the rest (`ProfileInfo.proven`, `enhanced`, `edited`, `left_out`; the same in `LibraryMap`). `Evidence` and `Shared` have `enhanced` and `edited`: it rests on an equation a model read, or the person wrote, that is not proven. How a formula is set (bold, upright, a line under a letter, spaces) is no part of its form; lines of plain text that look like an equation are no longer equations; profiles of older rules are made again when a library is open, and until then their formulas are not used; an equation proven, looked at or edited later, or an edit taken back (`document.equation_checked`) is taken over without making the profile again.
- 0.11.0 (2026-12-25) — a faster map (docs/design/faster-map-2026-12-24.md): `map` is kept in memory and on disk and made anew only when something it is made of changes; names are searched and papers compared without repeating work, with the same links as before; the vectors Knowledge has of the same text and model are taken (`knowledge.passage_vectors`). No type changed. Discover asks the sources side by side and tells the works as they come (`connections.discovering.found`); the walk it opens with (one level, 10 works from each) and what its links are about are made ahead, by `Connections::prepare_ahead`.
- 0.10.0 (2026-12-24) — in parallel and ahead (design §21): `profile_library` profiles up to 60 papers together when a server on another computer answers their questions, makes the links again while papers are still coming, and has the three strongest links of each paper explained afterwards (server only); a card's windows go out together there. `Connections::prepare_ahead`, run by the Reader, profiles papers while Knowledge reads them. `connections.profiling` counts papers done and names the one just done. No change of types. Founder request 2026-12-24.
- 0.9.2 (2026-12-23) — an abbreviation is the method it stands for in that paper (`knowledge.meanings`), else none: Discover's labels, the methods of a profile, and what a model says is the paper's own. `Profile.meanings` keeps them; a profile is made again when a meaning that names a method changes. The fixed list of abbreviations is gone. An abbreviation makes a method a paper's own only where it stands in its own capitals (the French "les" is no large eddy simulation); `FUSE_VERSION` 7 makes the edges again once.
- 0.9.1 (2026-12-23) — the abbreviation of a method is found with the finder all engines share (`ep_text::abbreviations`), also in "(LES, see below)".
- 0.9.0 (2026-12-22) — fixes. `connections.profile_library` and Discover read every paper of the library, page by page (not the first 200). A method's name is found in singular or plural wherever it stands in a quote, title or abstract. Making the edges again keeps the methods a model read as the paper's own (profile `Mention.own`) and why an explanation was dropped. DOIs and arXiv ids are read in one spelling (`ep_text::ids`): old arXiv ids (`solv-int/9701001`) are no longer cut at their `v`. `PROFILE_VERSION` 5 (profiles are made again when next profiled; the source keys of kept ones are made again with the edges) and `FUSE_VERSION` 6 (edges are made again once). Kept answers follow the choice of models. Internal: the shared bus link, model client, quote check, sentence cutter and id readers (`ep-bus`, `ep-inference-client`, `ep-text`); the prompts are the engine's `facade/assets/prompts.toml`, words unchanged; an answer of another engine that does not read is now `bad_output` (was `output`), and calls to other engines keep who asked. Profiling reads a paper's pages in one `document.paper_text` call (running heads and feet no longer give equation lines). Additive.
- 0.8.0 (2026-12-21) — after the evaluation of 3659b91 (design §20): `Edge.explanation_dropped` (`not_related`, `no_sentence`, `too_long`, `no_quotes`, `unknown_quote`, `made_up_quote`, `unreadable`) says why an asked explanation was not kept, and the explainer is given what the link stands on (prompt 2); `ProfileInfo.unembedded` counts paragraphs the embedding model refused (each is embedded alone, then shorter, before it is given up); `connections.methods` lists the paper's own methods first; a card is made from the section of the paper's own method, with quotes of at most about 30 words (prompt 2) and room for its answer; profiling asks the local model, once per text, for the paper's own methods and keeps only those whose name is in a quote of the paper (`own.rs`); pack pages that are no way of doing are not nodes; `PROFILE_VERSION` 4 and `FUSE_VERSION` 5 make profiles and edges again; explanation prompt 4 (the sentence and its quotes before the verdict). Discover starts from the title, DOI and arXiv id of page one, asks the sources' whole reference list when the paper's own read short, and reads a library paper's kind from its opening. Additive. Founder request 2026-12-21.
- 0.7.0 (2026-12-18) — what a link stands on (design §19): `Edge.shared: [ConnectionShared { channel, name, a?, b?, relation?, steps, cites, count, score }]` (the equation with each paper's name of it and the special cases between the forms, the methods with each paper's own name, sources, terms, closest sections; empty on edges kept before); `EvidenceSource::Known` for a relation the engine knows without a pack; `LinkTopic.kind`, `a_name`, `b_name`, `relation`, `shared_refs` and `TopicCount.kind`; the registry starts from a built-in table of method names and relations; kept edges are made again once when the way they are made changes. Additive. Founder request 2026-12-18.
- 0.6.0 (2026-12-18) — Discover (design §18.9): `DiscoveredWork.phrases` (what each work is about, by the phrases it shares with a few others) and `DiscoveredWork.expanded`; `connections.discover_more` walks further from one work and adds what it finds; `connections.discover_links` names what each link is about and counts the topics. Founder request 2026-12-18.
- 0.5.0 (2026-12-17) — the map after first use (design §17.5): papers are placed and grouped by the words of their titles and openings (meaning only for a paper with no words), fields are cut where they are most apart and named by a method their papers present, an equation, their titles' words (`named_by: title`) or their openings' phrases; marks drop generic names, join names a PDF ran together, and rank those that join fields first; places are scaled so one far paper does not shrink the rest. `MapPaper.flat` and `DiscoveredWork.flat`: places laid out on a plane for the flat view. Discover (design §18.8): groups cut as the map's (a group of more than half the works cut again), named by the phrase their titles and abstracts share (`DiscoverCluster.name` is empty when they share none); a walk kept before is given flat places and named anew when read.
- 0.4.0 (2026-12-17) — after first use (design §18.7): Discover reads the paper's bibliography first, keeps the works most alike, links them by meaning (`near`), tells each work's kind; `pool` and `bibliography` counts. Before that, in the same version: the library map (design §17): `connections.map` places a folder's or a selection's papers in 3D by meaning, with fields, shared methods and equations; Discover (design §18): `connections.discover` walks a paper's references and citations, levels deep, and lays them out in 3D; event `connections.discovering`. Founder request 2026-12-17.
- 0.3.0 (2026-12-16) — E3–E10 (design §16): paper profiles, the method registry, the pack library, the source ladder, channels and fusion into typed edges, method cards and explanations with checked quotes; nine new commands, two events; registered in the Reader and the CLI.
- 0.2.0 (2026-12-16) — the knowledge pack format 1 (`pack` types, `PACK_FORMAT`), the page cutter in the core and the pack adapter, built ahead of E3–E5 so the Core download can start once allowed.
- 0.1.0 (2026-12-16) — first version (E1): read commands over the engine's tables and the pack shelf; the `Tables` and `PackShelf` ports with fakes and conformance tests; the SQLite tables of design §11.2.
