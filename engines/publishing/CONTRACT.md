# Publishing engine — contract

Version: 0.1.0      Stability: experimental      Tier: T1
Crates: `ep-publishing-contract` (types), `ep-publishing-core` (pure: names, styles, export formats), `ep-publishing` (facade)

## Purpose
Turn papers and references into citations and reference files (plan 2026-12-12 §7 C1; Draft 2.2
§14.11 publishing). Everything is formatted here, by hand-written rules for seven styles; no style
files and no network.

## Commands

| Command | Input → Output | Permission |
|---|---|---|
| `publishing.cite` | `CiteRequest { sources, style }` → `Cited { entries: [{ text, html }] }` | read |
| `publishing.export` | `ExportRequest { sources, format }` → `Exported { text, extension, keys }` | read |

A source is a paper of the library (`{ paper }`: its record, and the journal and year read from
the PDF's subject line), an entry of a paper's reference list (`{ paper, index }`: the fields the
Document engine read from it), or an item given whole (`{ item }`: a reference with the work it
was matched to and the entry as printed).

Styles: `apa` (APA 7), `ieee`, `chicago` (Chicago author-date, 17th), `acs`, `vancouver`,
`harvard` (Cite Them Right), `mla` (MLA 9). Numbered styles (`ieee`, `acs`, `vancouver`) number
the entries in the order given; the others sort them by first author, then year.

Formats: `bibtex` (`.bib`), `ris` (`.ris`), `csl_json` (`.json`), `endnote_xml` (`.xml`).

## Rules
- Names: "Family, Given", "Given Family" (with particles such as *van der*, *de*), and
  "Family IJ" (Vancouver form) are read; a name in a non-Latin script, or an organisation, is kept
  whole as written and never cut into initials.
- Titles and names are kept as written: no case changes, so Persian and other scripts are never
  altered. A missing year is "n.d." (*no date*).
- A detail missing from the item (journal, volume, issue, pages) is read from the printed entry
  when the entry has it.
- BibTeX keys are `surnameYEARfirstword` in plain lower-case letters (Better BibTeX's default),
  `ref` when the surname has no Latin letters; a second item with the same key gets `a`, `b`, ….
- `html` differs from `text` only by `<i>` and `<b>`; everything else is escaped.

## Errors
`not_found` (no such paper, or no such entry in its reference list), `empty` (no sources).

## Changelog
- 0.1.0 — `cite` and `export` (C1).
