# Review: M7 close — the Stage C screens in Light and Dark (2026-12-16)

**What was looked at:** the main reader screens and every part of `e2e/layout.mjs` (47 parts:
side panels, notes and their versions, Assistant, split, pins, peeks, translate, AI outline,
Settings with *Language model*, library, Ask, summary, Cite, Zotero, project, matrix, highlights)
in **Light and Dark** at 1400 × 950 and 100 % text, plus `e2e/screens.mjs` (all five themes,
the tool flyout, selection bar, margin view, card, focus mode, library, kit gallery). Made with
the release build of 9e2fb12 (the last code commit); shots in `target/release-check/review-m7/`
(`md-*` from `screens.mjs`, `m7-<part>-<theme>.png` from the layout parts, one theme at a time).

## Checklist (§16)

| Item | Result |
|---|---|
| Page stays the calmest thing; nothing appears without a user action | Yes. Pins, AI outline, translate and the matrix open only on request; the matrix fills only on *Fill the matrix*. |
| Kit components and tokens, no widths on content | Yes (`pnpm -r lint`, widths check). The two widths added below are within the control limit (≤ 180 px). |
| Fits; part in `e2e/layout.mjs` | Every part opens and fits in both themes (94 cases, nothing spills, cut, off the window or touching). |
| Light and Dark | Checked by eye; one problem in Dark (chosen chips, below). |
| Icons from the set, named | `screens.mjs` audit: every icon-only button has a name and a tooltip; the top bar is one row. |
| Every state | Empty states read well (*No edits yet…*, *No highlights or comments here*, *No server added*); the matrix shows `…` while a cell waits. |
| AI: on request, evidence, Stop, short | Yes: matrix cells say they rest on the paper's words; Assistant labels *This paper*. |

## Found and fixed

1. **Chosen chip unclear in Dark.** *Section outline | AI outline* and History *Edits | AI* took
   the button's grey background in Dark, so both chips looked alike; only a border told them
   apart, and in Dark that border was hard to see. Chips now have no background of their own,
   and a chosen chip (`aria-pressed`) has the accent border, the soft accent background and the
   accent colour, in every theme (one rule in `reader.css` instead of two).
2. **Matrix: paper titles one word a line.** The row heading of the cross-paper matrix had no
   minimum, so with four columns the titles shrank to one word a line and the rows grew tall. The
   heading now keeps 160–220 px.
3. **Highlights: the search box cut its own placeholder** (*Search highlights and*). The search
   now takes the room left in the tool row.

All three were checked on a new release build in both themes
(`target/release-check/review-m7-after/`).

## Seen, not changed (larger; items for later)

1. **Section outline starts late.** For arXiv 2111.12066 the outline begins at *2 Related Work*;
   *1. Introduction* and the first subsection of each section (2.1, 3.1, 4.1, 5.1) are missing.
   Heading detection (`engines/document/core/src/intel/headings.rs`) needs a golden check on
   numbered headings with a dot and on first subsections; it touches the document engine and the
   knowledge sections built on it, so it is not a review fix.
2. **Pinned reference keeps the PDF's broken accents** (*Gomis, ´ M. Huang*, *Yelekc ̧i*). The
   reference card shows the entry's raw text; `tidy_title` (knowledge facade) cleans only titles.
   The tidying belongs in the document engine's entry text, for every place an entry is shown.
3. **Narrow split pane: a tab is cut without "…".** The tab strip scrolls rather than shrinking
   its tabs, so in a narrow pane a title ends mid-word at the pane edge. Shrinking tabs to a
   minimum with an ellipsis needs a decision on the order of tabs that no longer fit.
4. **Split pane shows a horizontal scroll bar** at 50 % and 82 % although the page fits. Seen
   with the Assistant and the pin window open; to be traced in the viewer's width sums.
5. **A note marker on a highlight covers a letter** of the text it marks (the dot at the end of
   the highlight on page 1). The markers sit on the text line; moving them to the margin is a
   design change of the annotation layer.
6. Tauri prints *Couldn't find callback id* warnings when the gallery reloads the page while a
   command runs; harmless, seen only in the review script.
