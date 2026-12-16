# Sample pages for `cargo xtask wiki-pack sample`

Hand-written pages in Wikipedia's markup, made for the pack builder's tests (design
`docs/design/connections-2026-12-16.md` §9.8). They are not copied from Wikipedia; they only
look like its pages: templates, references, tables, lists, display formulas, skipped sections,
redirects and relation sentences.

- `scope.toml`: a scope like `engines/connections/packs/core.toml`, over one small tree.
- `categories.toml`: the category tree (pages and subcategories of each category).
- `pages.toml`: each page's id, revision, Wikidata item, short description, redirects and file.
- `wikidata.toml`: the English labels of each item's *instance of* classes, and its aliases.
- `pages/*.wiki`: the page texts.
