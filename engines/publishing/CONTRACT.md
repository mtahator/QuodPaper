# Publishing engine — contract

Version: 0.4.0      Stability: experimental      Tier: T1
Crates: `ep-publishing-contract` (types), `ep-publishing-core` (pure: names, styles, export formats), `ep-publishing` (facade)

## Purpose
Turn papers and references into citations and reference files (plan 2026-12-12 §7 C1; Draft 2.2
§14.11 publishing). Everything is formatted here, by hand-written rules for seven styles; no style
files and no network.

## Commands

| Command | Input → Output | Permission |
|---|---|---|
| `publishing.cite` | `CiteRequest { sources, style }` → `Cited { entries: [{ text, html, missing? }] }` (`missing`: `authors`, `year`, `container` that are not known) | read |
| `publishing.export` | `ExportRequest { sources, format }` → `Exported { text, extension, keys }` | read |
| `publishing.export_notes` | `NotesExport { paper, format }` → `NotesExported { text, extension, bib, key }` | read |
| `publishing.export_library` | `LibraryExport { folder, papers? }` → `LibraryExported { folder, papers, annotated, notes, files }` | create |

A source is a paper of the library (`{ paper }`: its record with year and journal; what that lacks is
read from the PDF's subject line), an entry of a paper's reference list (`{ paper, index }`: the fields the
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

## The library as files (`publishing.export_library`, plan C10)
Your files stay yours: the library (or the papers given) is written to a folder that works
without the app.

```
<folder>/
  README.md            what is here
  library.bib          BibTeX, each entry with file = {papers/<key>.pdf}
  papers/<key>.pdf     the PDF, with its annotations written in (an incremental update)
  notes/<key>.md       the paper's notes, as Markdown
  highlights/<key>.md  each mark: page, kind, the marked text, the comment
```
- `<key>` is the paper's BibTeX key (plain lower-case letters and digits, `a`, `b`, … for a
  second one), so names are stable: exporting again into the same folder (a Git repository, say)
  rewrites the same files, and only what changed shows in a diff. Nothing is ever deleted there.
- Each PDF is the paper's own file. Annotations not yet saved into it are saved first, exactly as
  *Save into PDF* does (`document.annotate`, then `workspace.set_paper_file`; the previous version
  stays in the library), so any PDF reader shows them and the app reads them back when the file is
  added again.
- In notes, a place link `loc:<page>/<y>` becomes `../papers/<key>.pdf#page=<page>`.
- Text files are UTF-8 with `\n` line ends, ordered by page then place, so a second export of
  the same library writes the same bytes.

## Notes to write with (`publishing.export_notes`, P1.M7.PUB.1)
A paper's highlights (by page, then place) and its notes, under its title and APA reference:
`markdown` cites with Pandoc's `[@key, p. 4]`; `typst` with `@key[p. 4]` and ends with
`#bibliography("<key>.bib")`. `bib` is the paper's BibTeX entry under that key. In the notes, place
links (`[p. 4](loc:4/…)`) become citations of that page; Typst gets headings, bold and italic, and
everything else is escaped. Nothing is changed in the library.

## Errors
`not_found` (no such paper, or no such entry in its reference list), `empty` (no sources, or no
papers to export), `io` (the folder cannot be written).

## Changelog
- 0.4.0 (2026-12-25) — a paper's year and journal come from the library (`Paper.year`, `venue`); `Entry.missing` says what is not known.
- 0.3.0 — `export_notes`: highlights and notes as Markdown or Typst, with citations and pages (C12, PUB.1).
- 0.2.0 — `export_library`: the library as a folder of files (C10).
- 0.1.0 — `cite` and `export` (C1).
