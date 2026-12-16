# Connections engine — contract

Version: 0.1.0      Stability: experimental      Tier: T1
Crates: `ep-connections-contract` (types), `ep-connections-core` (pure: graph queries, equation signatures, ports and their fakes), `ep-connections-adapter-store` (the engine's tables and the pack folder), `ep-connections-adapter-pack` (writes and reads one pack), `ep-connections` (facade)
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
| `Tables` | the engine's tables: edges, evidence, method nodes, names, relations, method uses, profiles | `fake::MemoryTables` | `ep-connections-adapter-store::StoreTables` (SQLite, `ep-store` migrations) |
| `PackShelf` | the installed knowledge packs (read only) | `fake::FixedPacks` | `ep-connections-adapter-store::PackFolder` (one folder per pack, `manifest.toml`) |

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
| `connections.profile_paper` | `{ paper, force }` → `Profile` | create | planned (E3) |
| `connections.trace` | `{ node \| method_use }` → the source ladder for it | create · network | planned (E7) |
| `connections.pack_install` / `pack_remove` / `pack_update` | `{ id }` → `PackInfo` | create · network | planned (E6) |

Types:
- `Edge { id, a, b, kind: EdgeKind, confidence (0–1), channels: [ChannelScore { channel, score }], explanation?, evidence: [Evidence { side: a | b | node, source: paper | pack | source, paper?, page?, quote }] }`. `a` and `b` are paper ids; `a < b` is not promised.
- `EdgeKind`: `same_equation`, `same_method_other_names`, `same_method`, `special_case`, `method_applied_to_problem`, `same_problem`, `cross_field_analogy`, `shared_data`, `shared_source`, `related` (design §10.3).
- `Channel`: `equation`, `method`, `meaning`, `abstract`, `words`, `quantities`, `data`, `sources` (design §10.1).
- `MethodNode.names: [NodeName { name, field?, seen_in? }]`; `relations: [NodeRelation { relation, node }]` with `Relation`: `equivalent`, `special_case_of`, `generalisation_of`, `variant_of`, `same_family` (design §7).

Guarantees:
- `related` and `graph` return edges in order of confidence, highest first; ties by edge id. Edges below `min_confidence` or of other `kinds` are left out; `graph.papers` lists every paper with an edge kept.
- With no profiles and no packs everything answers empty (no error): the engine works before E3 fills it.
- `evidence` quotes are stored only after they were found word for word (E9); the store does not check them.

Error kinds: `not_found` (no edge or node with that id), `bad_input` (a limit of 0, a confidence outside 0–1), `store` (the tables or the pack folder could not be read), and, with later steps, `no_profile`, `no_pack`, `network_off`, `air_gapped`, `not_open_access`, `source_failed` (design §11.1).

Not on the hosts' buses yet: the Reader and the CLI register the engine with E3 (the first command
that fills it), and the window's commands come with E10 (`allowed-commands.json`, bindings).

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
- 0.2.0 (2026-12-16) — the knowledge pack format 1 (`pack` types, `PACK_FORMAT`), the page cutter in the core and the pack adapter, built ahead of E3–E5 so the Core download can start once allowed.
- 0.1.0 (2026-12-16) — first version (E1): read commands over the engine's tables and the pack shelf; the `Tables` and `PackShelf` ports with fakes and conformance tests; the SQLite tables of design §11.2.
