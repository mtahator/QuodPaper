# ADR-018: Open core under Apache-2.0, commercial QuodLab in its own private repository

Status: **accepted** (founder decision, 2026-12-21). The licence change itself is made in the launch steps below; until then the code stays "all rights reserved".
Date: 2026-12-21
Plan reference: Draft 2.2 §25 (business model), decision table ("Code licence"); Phase 1 M7 (BRG.3), M8

## Context
The repository is public, `Cargo.toml` says `LicenseRef-Proprietary`, and there is no `LICENSE` file: anyone can read the code, but nobody knows their rights. A 10-persona review (2026-12-21) found this, with no README and no release, to be the main reason nobody would try the app. The plan wants a free Reader, paid Pro, Lab and Enterprise tiers, engine licensing, and an open project format, skill format and SDK.

## Decision
1. **Two repositories.**
   - `mtahator/QuodPaper`: **public**, this repository (renamed from `electrolab` on 2026-12-21). The Reader and the open core.
   - `mtahator/QuodLab`: **private**, commercial. The Lab and every paid part. Its own docs describe its structure (`README.md`, `docs/`).
2. **Licences.**
   - QuodPaper: **Apache-2.0** for all code, contracts, schemas, formats and the SDK.
   - QuodLab: **commercial licence**, all rights reserved.
   - Data keeps its own licence: packs built from Wikipedia are **CC BY-SA** (they may be sold for convenience and updates, but anyone may share them); fixture papers keep theirs (most are CC BY; each is checked before it is published).
3. **The line between free and paid.** A single researcher gets a complete, excellent free Reader; people pay when they work as a team, need the Lab, or are an organisation. There are **no artificial limits** in the free code (anyone could remove them).

   | QuodPaper (free, Apache-2.0) | QuodLab (paid, commercial) |
   |---|---|
   | Foundation: types, bus, store, blob, events, policy, config, telemetry, OS ports and adapters | Lab host (desktop) and its UI |
   | Engines: document, workspace, inference, knowledge, understanding, publishing | Realization (experiments; full engine behind the contract here) and Execution |
   | Connections core: 3D map of your own library, local graph search, Discover from references and citations through public sources, pack format, contract and builder, a small Core pack | Method graph and method panel content |
   | Realization **contract** and stub only | Group sync, lab server, shared libraries |
   | Hosts: Reader, CLI, MCP | Enterprise: lockable offline policy, SSO, audit log, signed MSI and support, private deployment |
   | UI kit and the Reader (`<PaperView>` export) | Pro: curated field packs (PINN, CFD, …) and their updates, our hosted "most alike works" index (later), cloud credits and remote-model plans |
   | A simple "offline only" switch | Large evaluation sets and the judges' hand labels (the judge questions themselves run in the free Reader and stay here, as do the fixtures and golden sets QuodPaper's own tests need) |

4. **One-way dependency.** QuodLab depends on QuodPaper, never the reverse. Nothing in QuodPaper may name, load or expect a QuodLab crate or package. QuodLab uses QuodPaper only through engine contracts, facades, the bus and the exported UI (`<PaperView>`, the kit).
5. **Core changes go to QuodPaper first.** If the Lab needs something from the core, it is added and tested in QuodPaper, released with a tag, then QuodLab moves its pin. If the feature must be paid, it becomes a QuodLab engine, not a change to the core.
6. **Contributions.** Outside contributions to QuodPaper are accepted only with a CLA, so the founder keeps the right to license the code commercially. No CLA is needed while the founder is the only author.
7. **The name is a trademark, not code.** Apache-2.0 does not grant the name; `NOTICE` and the README say so. The names are checked (marks, domains) before launch.

## Alternatives considered
| Option | Why not |
|---|---|
| Stay proprietary and public | No one can use it; IT departments and open-source users stop at once |
| FSL-1.1 (source-available, Apache-2.0 after 2 years) for everything | Protects the core longer, but many open-source users do not trust it; adoption first matters more for the Reader |
| AGPL-3.0 plus a commercial licence | Truly open, but some hospitals and law firms ban AGPL, and a competitor may still use it by publishing their code |
| One public repository with two licences (an `ee/` folder) | Paid code is visible to all and cannot be taken back once pushed; mixed licences confuse IT reviews; one wrong commit publishes paid code |
| Everything in one private repository, publish a mirror of the core | One place to work, but the mirror tooling can leak paid code, and the public history would not be the real one |

## Consequences
- Everything pushed before the licence change stays visible in history. It is "all rights reserved" until the Apache-2.0 `LICENSE` is added, and then covered by it.
- Launch steps, in order (tracked in the Phase 1 plan):
  1. Move the quality assets that are not part of the free product to QuodLab. **Done 2026-12-21:**
     - the judges' hand labels (`engines/knowledge/judges/*.labels.toml`) are now in QuodLab `quality/judges/`; the agreement test reads them through `EP_QUALITY_DIR`;
     - the judge questions (`engines/knowledge/judges/<name>.toml`) stay: the knowledge engine compiles them in and the free Reader uses them;
     - `fixtures/golden/` stays (about 110 KB; it drives QuodPaper's own tests and scores: chat, explain, intel, connections);
     - no large evaluation set or curated field pack exists yet; when one is made, it is made in QuodLab.
  2. Add `LICENSE` (Apache-2.0) and `NOTICE`; set `license = "Apache-2.0"` in `Cargo.toml` and `package.json`; add the CLA note to `CONTRIBUTING.md`.
  3. Write a product `README.md` (what it is, screenshots, honest status, install, what is local and what goes online).
  4. Protect `main` (green CI only).
  5. Tag `v0.1.0-alpha` and attach the Windows installer.
- `cargo xtask arch-check` keeps rule 4: QuodPaper's workspace has no dependency on any QuodLab crate, and no code names QuodLab.
- CI for QuodLab runs on GitHub's private-repository minutes (2,000 a month on the free plan, macOS counted ten times); heavy suites stay in QuodPaper's public CI.
- The product name in `product.toml` stays the one place that shows the Reader's name; QuodLab has its own.
