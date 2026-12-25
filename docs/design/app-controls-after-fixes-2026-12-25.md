# Every control again, after the fixes

Date: 2026-12-25 · The installer made from `feature/faster-map` (commit fb74729), unpacked on the same laptop ·
Before: `docs/design/app-audit-controls-2026-12-25.md` (version 0.2.0) · Plan: `docs/design/app-fix-plan-2026-12-25.md`,
phase 8

The same controls, pressed in the same way, on a copy of the same library with the same API model.
**370 of 375** controls have a number here. No "Fails", "Wrong" or "Poor" is left.

## How to read this

- **First change** and **settled** are the middle value of the runs, in ms, as in the first report. "Settled" also
  counts work behind the control: online sources, the model's answer, drawing pages.
- Against the first report, 69 controls settle faster, 261 are about the same and 40 look slower (†).
- **†** For these the window changes about as quickly as before. The rest of the time is an answer of the model or of an online
  source, or background work, and two copies of the app ran on the laptop at once. Most of
  the app's own calls behind them took 3 to 40 ms. The explanation of a table took 18–22 s here (before 5–8 s): each sentence
  is now checked against the paper. The checks have run side by side since: 5–12 s for six tables, asked twice each.
- **Function**: "Works" means that the control did what it does; for most of them that was seen by the change in the
  window and the calls to the engines, not by reading every result.

## Found while doing this, and corrected after these measurements

| Found | Now |
|---|---|
| The same words selected again after Escape showed no bar | The bar shows each time (`the_same_words_can_be_marked_again`) |
| *Quick read* said "Not found in the paper" for a number in a table | It reads the next passages too, and says that only parts were read (`quick_read_reads_on_before_it_says_not_found`) |
| One source that asks to wait ended the look-up of all references | The list is gone through to its end with the other sources |
| A reference that was open closed when the paper's details were saved | It stays open (`an_open_reference_stays_open`); the same for the notes' versions |
| "2 papers sorted into 1 folders" | "1 folder" |

The first four have a test. On the installer of commit 8ae67fd, with the same library and API model, *Quick read* gave the
number from the table, and the look-up of references went from 16 to 20 of 34 found while one source asked to wait.

## What the first audit had not tried

| Tried now | Result |
|---|---|
| *Create folders and move* | Works, with *Undo* |
| *Export as files* to the end | Works: the papers, notes, marks and a .bib |
| Discover with 2 levels, 5 for each work | Works: 60 works kept of 199 read, in more than a minute and a half |
| *Add its free copy*, *Discover and add* | Work: the paper is in the library; 19 works more |
| *Cite*, *Papers citing it*, *Related papers* of a linked reference | Work: 0.5 s, 1.7 s, 0.7 s |
| A linked reference with a free copy | Works: the copy is fetched and opened |
| *Ask Table 3* to its answer | Works: the right number, 3.3 s |
| *Add to project* | Works: two papers are copied, the same two are not added again; a folder that is no project is refused with the reason. The app itself has no way to make a project |

### Tried after that, on GitHub's computers

`e2e/controls.mjs` presses these on the installed app (Windows, made-up papers, a stand-in model, recorded sources),
so they are tried again with one command:

| Tried | Result |
|---|---|
| A library of 300 papers | Works: open after 0.9 s, a folder in 43 ms, all papers in 83 ms, no stop while scrolling |
| Library: list: Menu: *Move to* | Works: 2 ms |
| Library: matrix: *Copy as Markdown* | Works |
| Library: matrix: a page chip | Works: the page is open after 0.3 s |
| Until text can be selected, after a jump to another page | Works: 0.7 s |
| Side panel: *Contents*: a section | Works: 11 ms |
| Discover with 3 levels, 20 for each work | Works: 60 works kept of 199 read, 103 s; it says that it stopped at 200 |
| A page model downloaded to the end, then removed | Works |
| A server taken away | Works, with the stand-in server |
| A scanned paper: its words recognised, and added as text | Works on the installed app (`e2e/intel.mjs`, with a scan made for the test) |
| Linux, the window by hand (Ubuntu 24.04, X11, a computer of GitHub without a graphics card): the setup, a paper, scrolling, selecting, finding, zoom, Settings, the command list, right click, a small window | Works: the window is there after 0.1 s and drawn after 2 s. Mended on the way: the browser's own menu opened over the setup; a drag beside the text turned the page blue |
| Linux: *Print* | Works: the system's dialog opens and closes |
| Linux: the suites `selection`, `library`, `reader`, `pages`, `annotations`, `notes` | All 85 checks pass. Mended on the way: long words lay up to 4 px beside the print; Ctrl+Z did nothing in a text field |
**Still not tried:** paper coming out of a printer, an open Zotero (a stand-in answers in `e2e/library.mjs`), and
taking away the real server, which is a person's own setting.

## The controls

### Chat

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Ask (Facts) | 1 | 7 | 30033 | 24012 | – | Works; both halves are answered or named |
| Ask (quick read), maybe not in paper | 1 | 4 | 1821 | 1854 | – | Works |
| Ask the whole library | 2 | 3 | 71 | 12711 | – | Works: answers with the right papers † |
| Chats | 1 | 3 | 12 | 9 | – | Works |
| Confirm remove | 1 | 6 | 43 | 36 | – | Works |
| Mode option 0 | 1 | 2 | 9 | 6 | – | Works |
| Mode option 1 | 1 | 2 | 9 | 9 | – | Works |
| Mode option 2 | 1 | 1 | 10 | 28 | – | Works |
| Model menu | 1 | 2 | 20 | 8 | – | Works |
| New chat | 1 | 8 | 28 | 16 | – | Works |
| Open chat | 1 | 4 | 36 | 1009 | 63 | Works † |
| Remove chat | 1 | 3 | 18 | 21 | – | Works |
| Rename | 2 | 3 | 21 | 37 | – | Works |
| Scope menu | 3 | 3 | 10 | 16 | – | Works |
| Send | 1 | 2 | 14 | 9 | – | Works |
| Stop | 2 | 14 | 48 | 63 | – | Works; the chat is marked "Stopped" |
| The whole library | 1 | 2 | 11 | 15 | – | Works |
| Web toggle back | 1 | 5 | 5 | 8 | – | Works |
| Web toggle | 1 | 1 | 7 | 4 | – | Works |

### Commands

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Type a word | 2 | 10 | 3 | 708 | – | Works † |

### Discover

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| 3D | 2 | 4 | 18 | 6 | – | Works |
| A work in the list | 2 | 15 | 11 | 20 | – | Works |
| Filter | 2 | 7 | 62 | 65 | – | Works |
| Filter: 1000 | 1 | 6 | 7 | 9 | – | Works |
| Filter: All | 1 | 3 | 28 | 5 | – | Works |
| Filter: Any | 1 | 5 | 7 | 7 | – | Works |
| Filter: References | 1 | 5 | 15 | 7 | – | Works |
| Filter: a chip | 1 | 6 | 6 | 10 | – | Works |
| Filter: chip off | 1 | 3 | 2 | 4 | – | Works |
| Find a work: a word + Enter | 1 | 4 | 11 | 13 | – | Works |
| Fit | 2 | 2 | 4 | 4 | – | Works |
| Flat | 2 | 12 | 18 | 14 | – | Works |
| Journals | 1 | 11 | 31 | 22 | – | Works |
| One work | 1 | 2 | 79 | 45 | – | Works |
| Open Discover (kept walk or empty) | 1 | 8 | 49 | 8565 | – | Works † |
| Open | 6 | 3 | 3113 | 77 | 73 | Works; the time includes background work of the page |
| Overview | 1 | 5 | 6 | 7 | – | Works |
| Run (1 level, 10 per work) | 1 | 12 | 73546 | 4341 | – | Works: the works come one by one |
| Run (to stop) | 1 | 25 | 26 | 31 | – | Works: starts |
| Stop | 2 | 14 | 28 | 63 | – | Works at once; the works found before stay |
| What links them | 1 | 7 | 59 | 61 | – | Works (answer was kept) |
| Zoom in | 3 | 2 | 6 | 5 | 76 | Works |
| Zoom out | 3 | 2 | 8 | 5 | 105 | Works |

### History

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| 1 other branch | 1 | 14 | 14 | 20 | – | Works |
| Back to here | 1 | 4 | 52 | 64 | – | Works |
| Ctrl+Y after Back to here | 1 | 1 | 21 | 31 | – | Works |
| Mark this step | 1 | 5 | 510 | 535 | – | Works |
| Name a mark | 1 | 2 | 1 | 2956 | – | Works † |
| Open | 6 | 3 | 31 | 77 | 73 | Works |
| Show AI | 1 | 12 | 871 | 206 | – | Works |
| Show All | 1 | 6 | 12 | 8 | – | Works |
| Show Edits | 1 | 24 | 32 | 213 | – | Works † |

### Library: ask

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| A question | 1 | 1 | 18894 | 13392 | – | Works: right papers, the steps are shown |
| Open | 1 | 3 | 21 | 10 | – | Works |

### Library: cite sheet

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Copy BibTeX | 1 | 3 | 30 | 22 | – | Works |
| Copy | 1 | 2 | 3 | 2 | – | Works |
| Save as… | 1 | 14 | 6 | 11510 | – | Works † |

### Library: folders

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Confirm delete | 1 | 2 | 28 | 66 | – | Works |
| Drag a paper onto a folder | 1 | 2 | 141 | 191 | – | Works |
| Folder menu (⋯) | 1 | 2 | 14 | 13 | – | Works |
| Menu: Delete | 1 | 20 | 35 | 46 | – | Works |
| Menu: Keep offline | 1 | 4 | 44 | 78 | – | Works |
| Menu: Move folder to | 1 | 19 | 7 | 24 | – | Works |
| Menu: New folder inside | 1 | 11 | 22 | 16 | – | Works |
| Menu: Rename | 1 | 17 | 18 | 20 | – | Works |
| Name it, Enter | 1 | 3 | 30 | 64 | – | Works |
| New folder | 1 | 6 | 7 | 9 | – | Works |

### Library: from the web

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Allow | 1 | 1 | 97 | 30 | – | Works |
| Unknown DOI: Allow and download | 1 | 1 | 1008 | 3357 | – | Works: "No source knows this DOI" † |
| https://arxiv.org/abs/1706.03762 | 1 | 1 | 1033 | 291 | – | Works |

### Library: list

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Add tags | 1 | 5 | 31 | 11 | – | Works |
| Covers | 1 | 2 | 242 | 273 | – | Works |
| Ctrl+Z after a rename | 1 | 1 | 1 | 59 | – | Works: the old name is back † |
| F2 rename on a row | 1 | 2 | 10 | 6 | – | Works |
| From Zotero | 1 | 3 | 2066 | 349 | – | Works: the sheet is there at once |
| From the web: 10.9999/does-not-exist | 1 | 0 | 1 | 2723 | – | Works † |
| From the web: arXiv:1706.03762 | 1 | 0 | 12 | 4222 | – | Works: this form is accepted † |
| From the web: not an address | 1 | 1 | 16 | 21 | – | Works |
| Highlights | 1 | 3 | 44 | 32 | – | Works |
| Home | 4 | 2 | 187 | 63 | – | Works |
| List | 1 | 10 | 40 | 25 | – | Works |
| Menu: Attach | 1 | 14 | 7 | 35 | – | Works |
| Menu: Cite | 2 | 14 | 38 | 90 | – | Works † |
| Menu: Keep offline | 1 | 2 | 143 | 71 | – | Works |
| Menu: Rename | 1 | 9 | 8 | 13 | – | Works |
| Menu: Stop keeping | 1 | 3 | 203 | 74 | – | Works |
| Menu: Summary | 2 | 8 | 380 | 463 | – | Works |
| Paper menu (⋯) | 1 | 2 | 16 | 8 | – | Works |
| Paper menu | 1 | 3 | 18 | 22 | – | Works |
| Rename: type, Enter | 1 | 1 | 234 | 76 | – | Works |
| Search: clear | 1 | 1 | 178 | 23 | – | Works |
| Search: text only inside papers a phrase' | 1 | 2 | 177 | 241 | – | Works |
| Search: type a word | 1 | 4 | 194 | 188 | – | Works |
| Selection: Compare in a matrix | 1 | 2 | 50 | 24 | – | Works |
| Settings (empty library) | 1 | 2 | 44 | 395 | – | Works † |
| Sort: added | 1 | 1 | 175 | 12 | – | Works |
| Sort: opened | 1 | 1 | 176 | 12 | – | Works |
| Sort: title | 1 | 15 | 178 | 15 | – | Works |
| Tag filter in navigation | 1 | 3 | 247 | 13 | – | Works |
| Tag filter off | 1 | 3 | 282 | 28 | – | Works |
| Tags: type and Enter | 1 | 5 | 66 | 83 | – | Works |

### Library: matrix

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Fill again | 1 | 2 | 22133 | 3 | – | Works: the kept matrix is shown |
| Fill the matrix | 1 | 3 | 27526 | 10183 | – | Works: the kept matrix is shown |

### Library: navigation

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| A folder | 2 | 13 | 179 | 46 | – | Works |
| All papers | 1 | 18 | 191 | 42 | – | Works |
| Ask the library | 1 | 13 | 18 | 29 | – | Works |
| Highlights | 2 | 8 | 96 | 37 | – | Works |
| Home | 2 | 14 | 172 | 264 | – | Works † |
| Map | 1 | 3 | 3802 | 828 | 54 | Works |
| New folder | 1 | 9 | 9 | 13 | – | Works |
| Recently opened | 1 | 12 | 196 | 37 | – | Works |

### Library: selected papers

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Add to project (open) | 2 | 4 | 27 | 8 | – | Works |
| Add to project | 1 | 15 | 28 | 20 | – | Works |
| Compare in a matrix | 1 | 15 | 29 | 34 | – | Works |
| Ctrl+A | 1 | 2 | 11 | 4 | – | Works |
| Ctrl+Z undoes the removal | 1 | 1 | 216 | 65 | – | Works |
| Escape clears | 1 | 1 | 5 | 1 | – | Works |
| Export as files | 2 | 16 | 20 | 214 | – | Works † |
| Make summaries (AI) | 1 | 3 | 26 | 19 | – | Works |
| Map of the selection | 1 | 4 | 2202 | 541 | – | Works |
| Move to | 1 | 4 | 29 | 8 | – | Works |
| Remove (3 papers) | 1 | 4 | 66 | 86 | – | Works |
| Shift+click selects a range | 1 | 7 | 75 | 43 | – | Works |
| Suggest folders (AI) | 1 | 5 | 789 | 3062 | – | Works † |
| Suggest folders (whole run) | 2 | 4 | 8322 | 8866 | – | Works |
| Tick one paper | 1 | 4 | 48 | 7 | – | Works |
| Undo in the toast | 1 | 3 | 78 | 77 | – | Works |

### Library: summary

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| (until finished) | 1 | 119 | 18023 | 34865 | – | Works: a new summary with the API model † |
| Make it again | 1 | 18 | 4 | 33 | – | Works |

### Library: top bar

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Add PDF (Ctrl+O) | 1 | 3 | 6 | 7 | – | Works |
| Export papers to a folder… | 1 | 14 | 12 | 17 | – | Works |
| Export papers | 1 | 18 | 28 | 20 | – | Works |
| Import from Zotero… | 1 | 4 | 2114 | 354 | – | Works: the sheet is there at once |
| Library | 2 | 7 | 18 | 61 | – | Works |
| More | 2 | 13 | 29 | 30 | – | Works |
| Open from a web address or DOI (Ctrl+Shift+O) | 1 | 3 | 34 | 26 | – | Works |
| Settings | 2 | 28 | 527 | 1100 | 58 | Works; the first opening is slower † |
| Theme | 2 | 9 | 10 | 20 | – | Works |

### Map

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| 3D | 1 | 2 | 6 | 4 | – | Works |
| All | 1 | 3 | 8 | 375 | – | Works † |
| Box: a link to another paper | 1 | 5 | 3235 | 6728 | – | Works: the time is the AI explanation † |
| Box: a shared method | 1 | 1 | 30 | 30 | – | Works |
| Box: a topic | 1 | 2 | 12 | 7 | – | Works |
| Box: back to overview | 1 | 4 | 12 | 7 | – | Works |
| Choose a paper on the map | 1 | 4 | 27 | 10 | – | Works |
| Find: Enter | 1 | 1 | 3 | 4 | – | Works |
| Find: clear | 1 | 1 | 6 | 4 | – | Works |
| Find: type a word | 1 | 2 | 35 | 5 | – | Works |
| Fit | 1 | 2 | 4 | 3 | – | Works |
| Flat | 1 | 12 | 6 | 14 | – | Works |
| Open paper from its box | 1 | 3 | 995 | 965 | – | Works |
| Open the whole map | 3 | 4 | 3915 | 91 | – | Works |
| Related | 1 | 2 | 6 | 3 | – | Works |
| Same method | 1 | 2 | 12 | 4 | – | Works |
| Same method, other names | 1 | 2 | 5 | 3 | – | Works |
| Shared source | 1 | 2 | 5 | 3 | – | Works |
| Strong | 1 | 3 | 7 | 4 | – | Works |
| Zoom in | 1 | 2 | 6 | 3 | – | Works |
| Zoom out | 1 | 2 | 5 | 4 | – | Works |

### Marks on the page

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Arrow: drag on the page | 1 | 1 | 133 | 139 | – | Works |
| Click a mark | 1 | 1 | 12 | 13 | – | Works |
| Ctrl+Y | 1 | 2 | 17 | 9 | – | Works |
| Ctrl+Z | 2 | 1 | 21 | 17 | – | Works |
| Delete | 1 | 3 | 34 | 19 | – | Works |
| Draw an ellipse | 1 | 1 | 53 | 46 | – | Works |
| Draw: drag on the page | 1 | 3 | 209 | 14 | – | Works |
| Ellipse: drag on the page | 1 | 1 | 2086 | 131 | – | Works |
| Erase a mark | 1 | 1 | 23 | 17 | – | Works |
| Free text: Ctrl+Enter | 1 | 1 | 15 | 15 | – | Works |
| Free text: click | 1 | 1 | 36 | 24 | – | Works |
| Green | 1 | 2 | 26 | 22 | – | Works |
| Hide annotations | 1 | 4 | 58 | 26 | – | Works |
| Highlight: drag over a line | 1 | 1 | 557 | 159 | – | Works |
| Line: drag on the page | 1 | 1 | 234 | 133 | – | Works |
| Note: click and type | 1 | 46 | 60 | 51 | – | Works |
| Rectangle: drag on the page | 1 | 1 | 372 | 141 | – | Works |
| Reply | 1 | 3 | 3 | 3 | – | Works |
| Save into PDF (Ctrl+S) | 1 | 1 | 683 | 55 | – | Works |
| Show annotations | 1 | 7 | 67 | 13 | – | Works |
| Squiggly: drag over a line | 1 | 2 | 993 | 168 | – | Works |
| Strike out: drag over a line | 1 | 2 | 763 | 12 | – | Works |
| Text: click and type | 1 | 11 | 54 | 12 | – | Works |
| Tool: Arrow | 1 | 14 | 552 | 40 | – | Works |
| Tool: Draw | 1 | 6 | 98 | 27 | – | Works |
| Tool: Ellipse | 2 | 4 | 77 | 26 | – | Works |
| Tool: Eraser | 1 | 2 | 10 | 7 | – | Works |
| Tool: Highlight | 1 | 3 | 110 | 75 | – | Works |
| Tool: Line | 1 | 4 | 568 | 24 | – | Works |
| Tool: Note | 1 | 4 | 74 | 27 | – | Works |
| Tool: Rectangle | 1 | 3 | 95 | 31 | – | Works |
| Tool: Select | 1 | 11 | 22 | 15 | – | Works |
| Tool: Squiggly | 1 | 3 | 96 | 66 | – | Works |
| Tool: Strike out | 1 | 3 | 48 | 82 | – | Works |
| Tool: Text | 2 | 16 | 520 | 520 | – | Works |
| Tool: Underline | 1 | 4 | 1464 | 528 | – | Works |
| Underline: drag over a line | 1 | 2 | 1015 | 514 | – | Works |

### Notes

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Back to notes | 2 | 4 | 25 | 35 | – | Works |
| Choose a version | 2 | 19 | 50 | 43 | – | Works |
| Copy the example | 1 | 2 | 13 | 15 | – | Works |
| Earlier versions (list) | 1 | 10 | 41 | 50 | – | Works |
| Earlier versions | 3 | 4 | 53 | 44 | – | Works |
| Notes in the margin | 2 | 3 | 432 | 339 | 67 | Works |
| Open | 6 | 3 | 738 | 77 | 73 | Works |
| Restore a version | 1 | 11 | 92 | 81 | – | Works; can be undone |
| Suggest how to continue | 3 | 5 | 2474 | 3929 | – | Works: a text each time † |
| Tab keeps the suggestion | 1 | 1 | 508 | 623 | – | Works: a text each time |
| Type a sentence | 1 | 2 | 625 | 628 | – | Works |
| Writing help | 1 | 2 | 90 | 89 | – | Works |

### Reader More menu

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Compact layout | 1 | 2 | 47 | 54 | 109 | Works |
| Continuous | 1 | 2 | 220 | 65 | – | Works |
| Export notes as Markdown | 1 | 2 | 10 | 15 | – | Works |
| Export notes as Typst | 1 | 2 | 10 | 12 | – | Works |
| Keyboard shortcuts | 1 | 3 | 19 | 28 | – | Works |
| Notes in the margin | 1 | 3 | 334 | 339 | – | Works |
| Open in your PDF app | 1 | 2 | 9 | 10 | – | Works |
| Open | 1 | 3 | 46 | 28 | – | Works |
| Print | 1 | 2 | 18 | 10 | – | Works |
| Save a copy | 1 | 2 | 245 | 12 | – | Works |
| Single page | 2 | 2 | 1013 | 922 | – | Works |
| Two pages | 1 | 3 | 982 | 1115 | 50 | Works |

### Reader top bar

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Chat | 4 | 3 | 22 | 566 | 63 | Works † |
| Find | 1 | 3 | 188 | 16 | – | Works |
| History of this paper | 4 | 2 | 517 | 527 | – | Works |
| Library | 5 | 7 | 41 | 34 | – | Works |
| More | 2 | 13 | 36 | 30 | – | Works |
| Notes | 4 | 6 | 92 | 1050 | 64 | Works † |
| Page | 1 | 14 | 53 | 287 | – | Works † |
| Settings | 5 | 3 | 606 | 390 | 58 | Works |
| Side panel | 4 | 3 | 1160 | 231 | 82 | Works |
| Split view | 1 | 3 | 999 | 959 | – | Works |
| Split view: close (Ctrl+\\) | 1 | 1 | 1055 | 995 | – | Works |
| Theme | 2 | 9 | 26 | 20 | – | Works |
| Zoom in | 1 | 5 | 456 | 183 | 76 | Works |
| Zoom out | 1 | 3 | 1092 | 1058 | 105 | Works |

### Reader: cards and pins

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Click a citation | 1 | 20 | 317 | 313 | – | Works |
| Click a figure link | 1 | 2 | 30 | 26 | – | Works |
| Hover a figure link | 1 | 116 | 369 | 1076 | – | Works † |
| Pin a card | 1 | 4 | 86 | 22 | – | Works |

### Reader: find

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Close | 1 | 2 | 21 | 17 | – | Works |
| Next | 1 | 4 | 361 | 354 | – | Works |
| Open a result | 5 | 5 | 996 | 944 | 113 | Works |
| Previous | 1 | 2 | 361 | 380 | – | Works |
| Type a word | 1 | 10 | 717 | 708 | – | Works |
| Word forms Exact Similar | 1 | 8 | 12 | 8 | – | Works |

### Reader: keys

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Bookmark (ctrl+d) | 1 | 1 | 12 | 25 | – | Works |
| Chat (ctrl+shift+a) | 1 | 1 | 216 | 483 | 57 | Works † |
| Chat off (ctrl+shift+a) | 1 | 1 | 208 | 193 | – | Works |
| Commands (ctrl+k) | 1 | 1 | 57 | 18 | – | Works |
| End (End) | 1 | 1 | 932 | 483 | – | Works |
| Escape (Escape) | 3 | 1 | 1 | 1 | – | Works |
| Find (ctrl+f) | 1 | 1 | 74 | 103 | – | Works |
| Find in all (ctrl+shift+f) | 1 | 1 | 13 | 11 | – | Works |
| Fit width (ctrl+0) | 1 | 1 | 1 | 1 | – | Works |
| Focus mode (ctrl+.) | 1 | 1 | 623 | 567 | 70 | Works |
| Focus mode off (ctrl+.) | 1 | 1 | 136 | 34 | – | Works |
| Full screen (F11) | 1 | 1 | 23 | 4 | – | Works |
| Full screen off (F11) | 1 | 1 | 134 | 103 | – | Works |
| Home (Home) | 1 | 1 | 512 | 402 | – | Works |
| Notes (ctrl+shift+n) | 1 | 1 | 607 | 591 | 78 | Works |
| Notes off (ctrl+shift+n) | 1 | 1 | 203 | 345 | – | Works † |
| Page down (PageDown) | 1 | 1 | 621 | 607 | – | Works |
| Settings (ctrl+,) | 1 | 1 | 69 | 92 | – | Works |
| Side panel (ctrl+b) | 1 | 1 | 17 | 5 | – | Works |
| Side panel on (ctrl+b) | 1 | 3 | 49 | 76 | 52 | Works |
| Zoom in (ctrl+=) | 1 | 1 | 41 | 42 | – | Works |
| Zoom out (ctrl+-) | 1 | 1 | 35 | 16 | – | Works |

### Reader: opening

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Open a paper (first time) | 1 | 7 | 187 | 350 | – | Works † |
| Right click on tab | 1 | 4 | 44 | 288 | – | Works † |

### Reader: selected text

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Bar: Add to notes | 1 | 2 | 1217 | 1038 | 69 | Works |
| Bar: Comment | 1 | 6 | 49 | 39 | – | Works |
| Bar: Explain (AI) | 1 | 7 | 5054 | 7185 | – | Works: the time is the AI answer † |
| Bar: Highlight: Blue | 1 | 14 | 49 | 47 | – | Works |
| Bar: Highlight: Green | 1 | 2 | 43 | 36 | – | Works |
| Bar: Highlight: Purple | 1 | 10 | 228 | 43 | – | Works |
| Bar: Highlight: Red | 1 | 11 | 36 | 44 | – | Works |
| Bar: Highlight: Yellow | 1 | 2 | 33 | 58 | – | Works |
| Bar: Squiggly | 1 | 6 | 45 | 40 | – | Works |
| Bar: Strike out | 1 | 11 | 45 | 44 | – | Works |
| Bar: Translate to English | 1 | 10 | 29 | 31 | – | Works |
| Bar: Underline | 1 | 48 | 34 | 82 | – | Works |
| Bar: Where is it used | 1 | 3 | 1911 | 38 | – | Works |
| Drag over text | 3 | 1 | 273 | 126 | – | Works |
| Right click on selection | 3 | 10 | 10 | 17 | – | Works |
| Right click on the page | 3 | 7 | 82 | 41 | – | Works |

### Reader: side panel

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| A bookmark in the list | 1 | 13 | 551 | 519 | – | Works |
| AI outline tab | 1 | 3 | 26 | 21 | – | Works |
| Add a bookmark | 1 | 10 | 68 | 182 | – | Works † |
| Bookmark this page | 1 | 7 | 40 | 34 | – | Works |
| Connected tab | 1 | 3 | 864 | 521 | – | Works |
| Find: a word | 1 | 15 | 343 | 308 | – | Works |
| Find: open a hit | 1 | 15 | 987 | 960 | – | Works |
| Open a paper | 1 | 3 | 288 | 205 | – | Works |
| Remove bookmark | 1 | 6 | 64 | 73 | – | Works |
| Tab | 1 | 5 | 5892 | 522 | – | Works |
| Tab: Annotations | 1 | 4 | 27 | 35 | – | Works |
| Tab: Bookmarks | 1 | 3 | 18 | 22 | – | Works |
| Tab: Connected | 1 | 5 | 1749 | 547 | – | Works |
| Tab: Contents | 1 | 4 | 86 | 56 | – | Works |
| Tab: Find | 1 | 3 | 35 | 25 | – | Works |
| Tab: Pages | 1 | 3 | 239 | 296 | – | Works |
| Tab: References | 1 | 3 | 33 | 27 | – | Works |

### Reader: tables

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Copy CSV | 1 | 4 | 52 | 16 | – | Works; says "Copied" |
| Copy image | 1 | 4 | 160 | 63 | – | Works; says "Copied" |
| Double click in a table | 1 | 15 | 9739 | 7740 | – | Works: explains the word |
| Explain Table 3 again | 1 | 6 | 5106 | 17832 | – | Works: a text each time † |
| Explain | 1 | 4 | 8306 | 22362 | – | Works: a text each time † |
| Open as table | 1 | 4 | 104 | 22 | – | Works |

### References

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| A reference | 1 | 8 | 9 | 14 | – | Works |
| Citing this paper | 2 | 7 | 1214 | 3540 | – | Works † |
| Look up all | 2 | 4 | 3461 | 589 | – | Works: says how many were found and that a source asks to wait, with *Go on* |
| One reference | 5 | 9 | 35 | 2828 | – | Works † |
| Open the tab | 1 | 3 | 569 | 512 | – | Works |
| Papers citing it | 1 | 4 | 17 | 18 | – | Rightly off for a reference that is not linked |
| Related papers | 2 | 7 | 959 | 332 | – | Works; a few works are off the subject |
| Tab | 4 | 71 | 228 | 341 | – | Works † |

### Settings

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Ctrl+Shift+F while Settings is open | 1 | 1 | 3 | 4 | – | Works |
| Escape closes it | 1 | 1 | 4 | 4 | – | Works |
| Open again | 1 | 7 | 65 | 124 | – | Works † |
| Open | 6 | 3 | 76 | 77 | 73 | Works |
| Page: Appearance | 1 | 29 | 3 | 30 | – | Works |
| Page: Chat | 1 | 6 | 6 | 8 | – | Works |
| Page: Knowledge packs | 1 | 4 | 19 | 11 | – | Works |
| Page: Language model | 2 | 13 | 9 | 15 | – | Works |
| Page: Page models | 1 | 11 | 19 | 16 | – | Works |
| Page: Sources | 1 | 4 | 13 | 5 | – | Works |

### Settings: Appearance

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Select App: back | 1 | 23 | 157 | 49 | – | Works |
| Select App: dark → light | 1 | 33 | 412 | 295 | – | Works |
| Select Paper: auto → original | 1 | 21 | 26 | 21 | – | Works |
| Select Paper: back | 1 | 14 | 35 | 39 | – | Works |
| Select Text size: 100 → 90 | 1 | 1 | 2 | 1 | – | Works |
| Select Text size: back | 1 | 1 | 1 | 1 | – | Works |
| Toggle back: Compact layout | 1 | 3 | 46 | 31 | – | Works |
| Toggle: Compact layout | 1 | 14 | 86 | 41 | – | Works |

### Settings: Chat

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Toggle back: Check links with the language model | 1 | 4 | 2 | 4 | – | Works |
| Toggle back: Understand papers by themselves, in the background | 1 | 4 | 318 | 253 | – | Works |
| Toggle: Check links with the language model | 1 | 4 | 3 | 5 | – | Works |
| Toggle: Understand papers by themselves, in the background | 1 | 14 | 4 | 15 | – | Works |

### Settings: Knowledge packs

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Add pack from folder (cancelled) | 1 | 4 | 6 | 4 | – | Works |

### Settings: Language model

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Add a server (open) | 1 | 1 | 19 | 50 | – | Works |
| Add a server: confirm | 1 | 16 | 2071 | 2073 | – | Works: a server that is not there shows "Not connected" after 2 s |
| Choose model folder (cancelled) | 1 | 4 | 33 | 18 | – | Works |
| Find models | 1 | 6 | 1385 | 869 | – | Works |
| Remove server (dummy) | 1 | 2 | 22 | 42 | – | Works |
| Search again | 1 | 3 | 45 | 41 | – | Works |
| Test again | 1 | 2 | 3050 | 1896 | – | Works |
| Toggle back: Use the graphics card | 1 | 3 | 26 | 2994 | – | Works † |
| Toggle: Use the graphics card | 1 | 15 | 24 | 168 | – | Works † |
| Where: API only (back) | 1 | 3 | 1861 | 888 | – | Works |
| Where: Hybrid | 1 | 4 | 159 | 73 | – | Works |
| Where: Local only | 1 | 4 | 76 | 44 | – | Works |

### Settings: Sources

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Toggle back: Look up references online | 1 | 2 | 326 | 2 | – | Works |
| Toggle: Look up references online | 1 | 1 | 30 | 24 | – | Works |

### Setup

| Control | Runs | First change (ms) | Settled before (ms) | Settled now (ms) | Longest block (ms) | Function |
|---|---|---|---|---|---|---|
| Back | 1 | 4 | 6 | 9 | – | Works |
| Connect a service | 1 | 2 | 3 | 4 | – | Works |
| Dark | 1 | 49 | 8 | 90 | – | Works † |
| Download a model | 1 | 41 | 10 | 44 | – | Works |
| Later | 1 | 2 | 34 | 28 | – | Works |
| Light | 1 | 6 | 9 | 9 | – | Works |
| Next (Look) | 1 | 2 | 4 | 4 | – | Works |
| Next (from AI model) | 1 | 2 | 7 | 5 | – | Works |
| Next (from Look) | 1 | 7 | 22 | 13 | – | Works |
| Next (from Online sources) | 1 | 3 | 47 | 8 | – | Works: sources stay as they were |
| Next (from Page understanding) | 1 | 3 | 16 | 7 | – | Works |
| Next (from Welcome) | 1 | 46 | 16 | 48 | – | Works |
| Next with a server that does not answer | 1 | 8 | 2115 | 2097 | – | Works: says that the model did not answer |
| Next | 2 | 15 | 480 | 354 | – | Works |
| Night | 1 | 5 | 8 | 8 | – | Works |
| OpenAI-compatible | 1 | 3 | 3 | 4 | – | Works |
| Sepia | 1 | 26 | 8 | 32 | – | Works |
| Start reading | 1 | 4 | 6 | 6 | – | Works |
