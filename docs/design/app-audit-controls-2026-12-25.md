# Every control: speed and function

Date: 2026-12-25 · Version 0.2.0 on Windows · Part of `docs/design/app-audit-2026-12-25.md`

375 buttons, menu items, keys and gestures, pressed one after another in the real app.
Numbers in brackets are the problems in the audit.

## How to read this

- **First change**: the first thing that changes on the screen. **Settled**: nothing changes any
  more and no call to the engines is running. Both are the middle value of the runs, in ms.
- **Settled** also counts work that goes on behind the control, such as drawing pages. A quick first
  change with a late settling still feels quick. Most controls were pressed once: take one number as
  a sign, not as an exact value.
- **Longest block**: the longest time the window could not answer. "–": none over 50 ms.
- **Speed** goes by the settled time: quick (to 100 ms), fine (to 300), noticeable (to 1000), slow.
- AI answers and online sources also depend on the server and the network.

### Chat

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Ask (Facts) | 1 | 5 | 30033 | – | slow | Right first half; the second half of the question is dropped (31) |
| Ask (quick read), maybe not in paper | 1 | 5 | 1821 | – | slow | Works |
| Ask the whole library | 4 | 1 | 71 | – | quick | **Fails**: error `not_found`, no answer (8) |
| Chats | 1 | 3 | 12 | – | quick | Works |
| Confirm remove | 1 | 8 | 43 | – | quick | Works |
| Mode option 0 | 1 | 2 | 9 | – | quick | Works |
| Mode option 1 | 1 | 2 | 9 | – | quick | Works |
| Mode option 2 | 1 | 2 | 10 | – | quick | Works |
| Model menu | 1 | 3 | 20 | – | quick | Works |
| New chat | 1 | 18 | 28 | – | quick | Works |
| Open chat | 1 | 3 | 36 | – | quick | Works |
| Remove chat | 1 | 3 | 18 | – | quick | Works |
| Rename | 2 | 3 | 21 | – | quick | Works |
| Scope menu | 3 | 2 | 10 | – | quick | Works |
| Send | 1 | 1 | 14 | – | quick | Works |
| Stop | 1 | 16 | 48 | – | quick | Works; the chat is marked "Stopped" |
| The whole library | 1 | 2 | 11 | – | quick | Works |
| Web toggle back | 1 | 3 | 5 | – | quick | Works |
| Web toggle | 1 | 3 | 7 | – | quick | Works |

### Commands

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Type a word | 1 | 3 | 3 | – | quick | Works |

### Discover

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| 3D | 1 | 13 | 18 | – | quick | Works |
| A work in the list | 1 | 4 | 11 | – | quick | Works |
| Filter | 2 | 16 | 62 | – | quick | Works |
| Filter: 1000 | 1 | 5 | 7 | – | quick | Works |
| Filter: All | 1 | 25 | 28 | – | quick | Works |
| Filter: Any | 1 | 5 | 7 | – | quick | Works |
| Filter: References | 1 | 9 | 15 | – | quick | Works |
| Filter: a chip | 1 | 4 | 6 | – | quick | Works |
| Filter: chip off | 1 | 2 | 2 | – | quick | Works |
| Find a work: a word + Enter | 1 | 4 | 11 | – | quick | Works |
| Fit | 1 | 2 | 4 | – | quick | Works |
| Flat | 1 | 16 | 18 | – | quick | Works |
| Journals | 1 | 12 | 31 | – | quick | Works |
| One work | 1 | 1 | 79 | – | quick | Works |
| Open Discover (kept walk or empty) | 1 | 4 | 49 | – | quick | Works |
| Open | 1 | 8 | 3113 | – | slow | Works; the time includes background work of the page |
| Overview | 1 | 4 | 6 | – | quick | Works |
| Run (1 level, 10 per work) | 1 | 7 | 73546 | – | slow | Works, but nothing is shown until the end; a full run took 261 s (15) |
| Run (to stop) | 1 | 10 | 26 | – | quick | Works: starts |
| Stop | 1 | 2 | 28 | – | quick | Works at once; the works found before stay |
| What links them | 1 | 8 | 59 | – | quick | Works (answer was kept) |
| Zoom in | 1 | 2 | 6 | – | quick | Works |
| Zoom out | 1 | 3 | 8 | – | quick | Works |

### History

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| 1 other branch | 1 | 11 | 14 | – | quick | Works |
| Back to here | 1 | 4 | 52 | – | quick | Works |
| Ctrl+Y after Back to here | 1 | 1 | 21 | – | quick | Works |
| Mark this step | 1 | 3 | 510 | – | noticeable | Works |
| Name a mark | 1 | 1 | 1 | – | quick | Works |
| Open | 1 | 3 | 31 | – | quick | Works |
| Show AI | 1 | 11 | 871 | – | noticeable | Works |
| Show All | 1 | 6 | 12 | – | quick | Works |
| Show Edits | 1 | 6 | 32 | – | quick | Works |

### Library: ask

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| A question | 1 | 1 | 18894 | – | slow | Works; right papers, slow, no steps shown (23) |
| Open | 1 | 3 | 21 | – | quick | Works |

### Library: cite sheet

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Copy BibTeX | 1 | 4 | 30 | – | quick | Works |
| Copy | 1 | 3 | 3 | – | quick | Works |
| Save as… | 1 | 3 | 6 | – | quick | Works |

### Library: folders

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Confirm delete | 1 | 3 | 28 | – | quick | Works |
| Drag a paper onto a folder | 1 | 2 | 141 | – | fine | Works |
| Folder menu (⋯) | 1 | 2 | 14 | – | quick | Works |
| Menu: Delete | 1 | 13 | 35 | – | quick | Works |
| Menu: Keep offline | 1 | 12 | 44 | – | quick | Works |
| Menu: Move folder to | 1 | 3 | 7 | – | quick | Works |
| Menu: New folder inside | 1 | 19 | 22 | – | quick | Works |
| Menu: Rename | 1 | 13 | 18 | – | quick | Works |
| Name it, Enter | 1 | 3 | 30 | – | quick | Works |
| New folder | 1 | 4 | 7 | – | quick | Works |

### Library: from the web

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Allow | 1 | 97 | 97 | – | quick | Works |
| Unknown DOI: Allow and download | 1 | 3 | 1008 | – | slow | Works: "No source knows this DOI" |
| https://arxiv.org/abs/1706.03762 | 1 | 1 | 1033 | – | slow | Works, but no authors and no year (13) |

### Library: list

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Add tags | 1 | 18 | 31 | – | quick | Works |
| Covers | 1 | 12 | 242 | 65 | fine | Works |
| Ctrl+Z after a rename | 1 | 1 | 1 | – | quick | Does nothing: a rename cannot be undone (36) |
| F2 rename on a row | 1 | 1 | 10 | – | quick | Works |
| From Zotero | 1 | 3 | 2066 | – | slow | Works, but nothing shows for 2 s when Zotero is closed (27) |
| From the web: 10.9999/does-not-exist | 1 | 1 | 1 | – | quick | Works |
| From the web: arXiv:1706.03762 | 1 | 1 | 12 | – | quick | Clear message, but the usual way to write an arXiv id is not accepted (34) |
| From the web: not an address | 1 | 1 | 16 | – | quick | Works |
| Highlights | 1 | 12 | 44 | – | quick | Works |
| Home | 1 | 3 | 187 | – | fine | Works |
| List | 1 | 3 | 40 | – | quick | Works |
| Menu: Attach | 1 | 2 | 7 | – | quick | Works |
| Menu: Cite | 2 | 3 | 38 | – | quick | Works |
| Menu: Keep offline | 1 | 2 | 143 | 139 | fine | Works |
| Menu: Move to | 1 | 3 | 9 | – | quick | Works |
| Menu: Rename | 1 | 5 | 8 | – | quick | Works |
| Menu: Stop keeping | 1 | 34 | 203 | – | fine | Works |
| Menu: Summary | 2 | 6 | 380 | – | noticeable | Works |
| Paper menu (⋯) | 1 | 3 | 16 | – | quick | Works |
| Paper menu | 1 | 3 | 18 | – | quick | Works |
| Rename: type, Enter | 1 | 6 | 234 | – | fine | Works |
| Search: clear | 1 | 1 | 178 | – | fine | Works |
| Search: text only inside papers a phrase' | 1 | 2 | 177 | – | fine | Works |
| Search: type a word | 1 | 3 | 194 | – | fine | Works |
| Selection: Compare in a matrix | 1 | 9 | 50 | – | quick | Works |
| Settings (empty library) | 1 | 4 | 44 | – | quick | Works |
| Sort: added | 1 | 1 | 175 | – | fine | Works |
| Sort: opened | 1 | 1 | 176 | – | fine | Works |
| Sort: title | 1 | 178 | 178 | – | fine | Works |
| Tag filter in navigation | 1 | 26 | 247 | – | fine | Works |
| Tag filter off | 1 | 35 | 282 | 56 | fine | Works |
| Tags: type and Enter | 1 | 8 | 66 | – | quick | Works |

### Library: matrix

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| A page chip | 1 | 10 | 4606 | 88 | slow | Works; the time includes background work of the opened paper |
| Copy as Markdown | 1 | 11 | 38 | – | quick | Works |
| Fill again | 1 | 15 | 22133 | – | slow | Works, but the same matrix is worked out again (22) |
| Fill the matrix | 1 | 5 | 27526 | – | slow | Works, but the same matrix is worked out again (22) |

### Library: navigation

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| A folder | 5 | 5 | 179 | – | fine | Works; waits 150 ms first (18) |
| All papers | 1 | 11 | 191 | – | fine | Works |
| Ask the library | 1 | 8 | 18 | – | quick | Works |
| Highlights | 1 | 8 | 96 | – | quick | Works |
| Home | 1 | 4 | 172 | – | fine | Works |
| Map | 1 | 12 | 3802 | 60 | slow | Works; empty window meanwhile (1, 2, 6) |
| New folder | 1 | 5 | 9 | – | quick | Works |
| Recently opened | 1 | 12 | 196 | – | fine | Works |

### Library: selected papers

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Add to project (open) | 1 | 13 | 27 | – | quick | Works |
| Add to project | 1 | 17 | 28 | – | quick | Works |
| Compare in a matrix | 1 | 17 | 29 | – | quick | Works |
| Ctrl+A | 1 | 5 | 11 | – | quick | Works |
| Ctrl+Z undoes the removal | 1 | 1 | 216 | 125 | fine | Works |
| Escape clears | 1 | 2 | 5 | – | quick | Works |
| Export as files | 1 | 20 | 20 | – | quick | Works |
| Make summaries (AI) | 1 | 3 | 26 | – | quick | Works |
| Map of the selection | 1 | 3 | 2202 | – | slow | Works; empty window meanwhile (1, 2, 6) |
| Move to | 1 | 18 | 29 | – | quick | Works |
| Remove (3 papers) | 1 | 3 | 66 | – | quick | Works |
| Shift+click selects a range | 1 | 36 | 75 | – | quick | Works |
| Suggest folders (AI) | 1 | 14 | 789 | – | noticeable | Works |
| Suggest folders (whole run) | 1 | 7 | 8322 | – | slow | Works |
| Tick one paper | 1 | 28 | 48 | – | quick | Works |
| Undo in the toast | 1 | 3 | 78 | – | quick | Works |

### Library: summary

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| (until finished) | 1 | 647 | 18023 | – | slow | Works: a new summary with the API model |
| Make it again | 1 | 4 | 4 | – | quick | Works |

### Library: top bar

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Add PDF (Ctrl+O) | 1 | 3 | 6 | – | quick | Works |
| Export papers to a folder… | 1 | 9 | 12 | – | quick | Works |
| Export papers | 1 | 22 | 28 | – | quick | Works |
| Import from Zotero… | 1 | 13 | 2114 | – | slow | Works, but nothing shows for 2 s when Zotero is closed (27) |
| Library | 1 | 3 | 18 | – | quick | Works |
| More | 1 | 12 | 29 | – | quick | Works |
| Open from a web address or DOI (Ctrl+Shift+O) | 1 | 16 | 34 | – | quick | Works |
| Settings | 1 | 10 | 527 | – | noticeable | Works; the first opening is slower |
| Theme | 1 | 3 | 10 | – | quick | Works |

### Map

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| 3D | 1 | 4 | 6 | – | quick | Works |
| All | 1 | 4 | 8 | – | quick | Works |
| Box: a link to another paper | 1 | 8 | 3235 | – | slow | Works: the time is the AI explanation |
| Box: a shared method | 1 | 2 | 30 | – | quick | Works |
| Box: a topic | 1 | 4 | 12 | – | quick | Works |
| Box: back to overview | 1 | 4 | 12 | – | quick | Works |
| Choose a paper on the map | 1 | 19 | 27 | – | quick | Works |
| Find: Enter | 1 | 1 | 3 | – | quick | Works |
| Find: clear | 1 | 1 | 6 | – | quick | Works |
| Find: type a word | 1 | 15 | 35 | – | quick | Works |
| Fit | 1 | 3 | 4 | – | quick | Works |
| Flat | 1 | 5 | 6 | – | quick | Works |
| Open paper from its box | 1 | 3 | 995 | 53 | noticeable | Works |
| Open the whole map | 3 | 4 | 3915 | – | slow | Works; empty window meanwhile (1, 2, 6) |
| Related | 1 | 5 | 6 | – | quick | Works |
| Same method | 1 | 8 | 12 | – | quick | Works |
| Same method, other names | 1 | 4 | 5 | – | quick | Works |
| Shared source | 1 | 4 | 5 | – | quick | Works |
| Strong | 1 | 5 | 7 | – | quick | Works |
| Zoom in | 1 | 3 | 6 | – | quick | Works |
| Zoom out | 1 | 3 | 5 | – | quick | Works |

### Marks on the page

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Arrow: drag on the page | 1 | 1 | 133 | – | fine | Works |
| Click a mark | 1 | 1 | 12 | – | quick | Works |
| Ctrl+Y | 1 | 3 | 17 | – | quick | Works |
| Ctrl+Z | 2 | 2 | 21 | – | quick | Works |
| Delete | 1 | 2 | 34 | – | quick | Works |
| Draw an ellipse | 1 | 1 | 53 | – | quick | Works |
| Draw: drag on the page | 1 | 1 | 209 | – | fine | Works |
| Ellipse: drag on the page | 1 | 3 | 2086 | 389 | slow | Works |
| Erase a mark | 1 | 1 | 23 | – | quick | Works |
| Free text: Ctrl+Enter | 1 | 1 | 15 | – | quick | Works |
| Free text: click | 1 | 1 | 36 | – | quick | Works |
| Green | 1 | 2 | 26 | – | quick | Works |
| Hide annotations | 1 | 9 | 58 | – | quick | Works |
| Highlight: drag over a line | 1 | 11 | 557 | 72 | noticeable | Works |
| Line: drag on the page | 1 | 2 | 234 | – | fine | Works |
| Note: click and type | 1 | 1 | 60 | – | quick | Works |
| Rectangle: drag on the page | 1 | 3 | 372 | 62 | noticeable | Works |
| Reply | 1 | 3 | 3 | – | quick | Works |
| Save into PDF (Ctrl+S) | 1 | 1 | 683 | – | noticeable | Works |
| Show annotations | 1 | 18 | 67 | – | quick | Works |
| Squiggly: drag over a line | 1 | 10 | 993 | 244 | noticeable | Works |
| Strike out: drag over a line | 1 | 4 | 763 | 197 | noticeable | Works |
| Text: click and type | 1 | 1 | 54 | – | quick | Works |
| Tool: Arrow | 1 | 11 | 552 | – | noticeable | Works |
| Tool: Draw | 1 | 20 | 98 | – | quick | Works |
| Tool: Ellipse | 2 | 7 | 77 | – | quick | Works |
| Tool: Eraser | 1 | 2 | 10 | – | quick | Works |
| Tool: Highlight | 1 | 14 | 110 | – | fine | Works |
| Tool: Line | 1 | 18 | 568 | – | noticeable | Works |
| Tool: Note | 1 | 9 | 74 | – | quick | Works |
| Tool: Rectangle | 1 | 20 | 95 | – | quick | Works |
| Tool: Select | 1 | 17 | 22 | – | quick | Works |
| Tool: Squiggly | 1 | 21 | 96 | – | quick | Works |
| Tool: Strike out | 1 | 5 | 48 | – | quick | Works |
| Tool: Text | 2 | 8 | 520 | – | noticeable | Works |
| Tool: Underline | 1 | 5 | 1464 | – | slow | Works |
| Underline: drag over a line | 1 | 6 | 1015 | 235 | slow | Works |

### Notes

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Back to notes | 2 | 4 | 25 | – | quick | Works |
| Choose a version | 2 | 15 | 50 | – | quick | Works |
| Copy the example | 1 | 4 | 13 | – | quick | Works |
| Earlier versions (list) | 1 | 6 | 41 | – | quick | Works |
| Earlier versions | 3 | 3 | 53 | – | quick | Works |
| Notes in the margin | 2 | 16 | 432 | 69 | noticeable | Works |
| Open | 1 | 3 | 738 | 134 | noticeable | Works |
| Restore a version | 1 | 13 | 92 | – | quick | Works; can be undone |
| Suggest how to continue | 3 | 4 | 2474 | – | slow | **Fails**: always "No suggestion this time." (10) |
| Tab keeps the suggestion | 1 | 1 | 508 | – | noticeable | Not testable: there is never a suggestion (10) |
| Type a sentence | 1 | 3 | 625 | – | noticeable | Works |
| Writing help | 1 | 3 | 90 | 50 | quick | Works |

### Reader More menu

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Compact layout | 1 | 3 | 47 | 61 | quick | Works |
| Continuous | 1 | 3 | 220 | – | fine | Works |
| Export notes as Markdown | 1 | 2 | 10 | – | quick | Works |
| Export notes as Typst | 1 | 3 | 10 | – | quick | Works |
| Keyboard shortcuts | 1 | 2 | 19 | – | quick | Works |
| Notes in the margin | 1 | 3 | 334 | – | noticeable | Works |
| Open in your PDF app | 1 | 2 | 9 | – | quick | Works |
| Open | 1 | 4 | 46 | – | quick | Works |
| Print | 1 | 2 | 18 | – | quick | Works |
| Save a copy | 1 | 1 | 245 | – | fine | Works |
| Single page | 1 | 11 | 1013 | 77 | slow | Works |
| Two pages | 1 | 2 | 982 | 102 | noticeable | Works |

### Reader top bar

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Chat | 1 | 3 | 22 | – | quick | Works |
| Find | 1 | 14 | 188 | – | fine | Works |
| History of this paper | 1 | 5 | 517 | 88 | noticeable | Works |
| Library | 1 | 4 | 41 | – | quick | Works |
| More | 1 | 4 | 36 | – | quick | Works |
| Notes | 1 | 4 | 92 | – | quick | Works |
| Page | 1 | 17 | 53 | – | quick | Works |
| Settings | 1 | 4 | 606 | 65 | noticeable | Works |
| Side panel | 1 | 10 | 1160 | 67 | slow | Works |
| Split view | 1 | 3 | 999 | 60 | noticeable | Works |
| Split view: close (Ctrl+\\) | 1 | 1 | 1055 | 120 | slow | Works |
| Theme | 1 | 4 | 26 | – | quick | Works |
| Zoom in | 1 | 2 | 456 | 115 | noticeable | Works |
| Zoom out | 1 | 3 | 1092 | 147 | slow | Works |

### Reader: cards and pins

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Click a citation | 1 | 8 | 317 | – | noticeable | Works |
| Click a figure link | 1 | 2 | 30 | – | quick | Works |
| Hover a figure link | 1 | 109 | 369 | – | noticeable | Works |
| Pin a card | 1 | 14 | 86 | – | quick | Works |

### Reader: find

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Close | 1 | 3 | 21 | – | quick | Works |
| Next | 1 | 9 | 361 | – | noticeable | Works |
| Open a result | 5 | 8 | 996 | 242 | noticeable | Works |
| Previous | 1 | 3 | 361 | – | noticeable | Works |
| Type a word | 1 | 6 | 717 | – | noticeable | Works |
| Word forms Exact Similar | 1 | 11 | 12 | – | quick | Works |

### Reader: keys

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Bookmark (ctrl+d) | 1 | 1 | 12 | – | quick | Works |
| Chat (ctrl+shift+a) | 1 | 1 | 216 | 57 | fine | Works |
| Chat off (ctrl+shift+a) | 1 | 1 | 208 | – | fine | Works |
| Commands (ctrl+k) | 1 | 6 | 57 | 52 | quick | Works |
| End (End) | 1 | 1 | 932 | – | noticeable | Works |
| Escape (Escape) | 3 | 1 | 1 | – | quick | Works |
| Find (ctrl+f) | 1 | 7 | 74 | – | quick | Works |
| Find in all (ctrl+shift+f) | 1 | 1 | 13 | – | quick | Works |
| Fit width (ctrl+0) | 1 | 1 | 1 | – | quick | Works |
| Focus mode (ctrl+.) | 1 | 1 | 623 | 67 | noticeable | Works |
| Focus mode off (ctrl+.) | 1 | 2 | 136 | 111 | fine | Works |
| Full screen (F11) | 1 | 5 | 23 | – | quick | Works |
| Full screen off (F11) | 1 | 1 | 134 | 50 | fine | Works |
| Home (Home) | 1 | 1 | 512 | – | noticeable | Works |
| Notes (ctrl+shift+n) | 1 | 1 | 607 | 59 | noticeable | Works |
| Notes off (ctrl+shift+n) | 1 | 1 | 203 | – | fine | Works |
| Page down (PageDown) | 1 | 1 | 621 | 74 | noticeable | Works |
| Settings (ctrl+,) | 1 | 1 | 69 | – | quick | Works |
| Side panel (ctrl+b) | 1 | 1 | 17 | – | quick | Works |
| Side panel on (ctrl+b) | 1 | 1 | 49 | – | quick | Works |
| Zoom in (ctrl+=) | 1 | 1 | 41 | – | quick | Works |
| Zoom out (ctrl+-) | 1 | 1 | 35 | – | quick | Works |

### Reader: opening

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| ... until text can be selected | 1 | 2 | 224 | 51 | fine | Works |
| Open a paper (first time) | 1 | 7 | 187 | – | fine | Works |
| Right click on tab | 1 | 6 | 44 | – | quick | Works |

### Reader: selected text

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Bar: Add to notes | 1 | 8 | 1217 | 189 | slow | Works |
| Bar: Comment | 1 | 15 | 49 | – | quick | Works |
| Bar: Explain (AI) | 1 | 8 | 5054 | – | slow | Works: the time is the AI answer |
| Bar: Highlight: Blue | 1 | 15 | 49 | – | quick | Works |
| Bar: Highlight: Green | 1 | 8 | 43 | – | quick | Works |
| Bar: Highlight: Purple | 1 | 14 | 228 | – | fine | Works |
| Bar: Highlight: Red | 1 | 5 | 36 | – | quick | Works |
| Bar: Highlight: Yellow | 1 | 2 | 33 | – | quick | Works |
| Bar: Squiggly | 1 | 4 | 45 | – | quick | Works |
| Bar: Strike out | 1 | 9 | 45 | – | quick | Works |
| Bar: Translate to English | 1 | 2 | 29 | – | quick | Works; from Persian, digits stay Persian (37) |
| Bar: Underline | 1 | 2 | 34 | – | quick | Works |
| Bar: Where is it used | 1 | 15 | 1911 | – | slow | Works |
| Drag over text | 1 | 1 | 273 | – | fine | Works |
| Right click on selection | 1 | 3 | 10 | – | quick | Works |
| Right click on the page | 1 | 11 | 82 | 53 | quick | Works |

### Reader: side panel

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| A bookmark in the list | 1 | 18 | 551 | – | noticeable | Works |
| AI outline tab | 1 | 3 | 26 | – | quick | Works |
| Add a bookmark | 1 | 16 | 68 | – | quick | Works |
| Bookmark this page | 1 | 8 | 40 | – | quick | Works |
| Connected tab | 1 | 2 | 864 | – | noticeable | Works, but waits for the packs (17) |
| Contents: a section | 1 | 7 | 976 | 177 | noticeable | Works |
| Find: a word | 1 | 13 | 343 | – | noticeable | Works |
| Find: open a hit | 1 | 12 | 987 | 139 | noticeable | Works |
| Open a paper | 1 | 3 | 288 | 53 | fine | Works |
| Remove bookmark | 1 | 4 | 64 | – | quick | Works |
| Tab | 1 | 32 | 5892 | – | slow | Works |
| Tab: Annotations | 1 | 4 | 27 | – | quick | Works |
| Tab: Bookmarks | 1 | 4 | 18 | – | quick | Works |
| Tab: Connected | 1 | 5 | 1749 | – | slow | Works |
| Tab: Contents | 1 | 6 | 86 | – | quick | Works |
| Tab: Find | 1 | 4 | 35 | – | quick | Works |
| Tab: Pages | 1 | 5 | 239 | – | fine | Works |
| Tab: References | 1 | 4 | 33 | – | quick | Works |

### Reader: tables

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Copy CSV | 1 | 18 | 52 | – | quick | Works; says "Copied" |
| Copy image | 1 | 19 | 160 | 58 | fine | Works; says "Copied" |
| Double click in a table | 1 | 14 | 9739 | – | slow | Works: explains the word |
| Explain Table 3 again | 1 | 5 | 5106 | – | slow | **Poor**: only "Table 3 gives" at normal depth (10) |
| Explain | 1 | 24 | 8306 | – | slow | **Poor**: only "Table 3 gives" at normal depth (10) |
| Open as table | 1 | 25 | 104 | – | fine | Works |

### References

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| A reference | 1 | 2 | 9 | – | quick | Works |
| Citing this paper | 1 | 10 | 1214 | – | slow | Works |
| Look up all | 1 | 11 | 3461 | – | slow | **Poor**: ends at the sources' limit (429) and says nothing (11) |
| One reference | 1 | 15 | 35 | – | quick | Works |
| Open the tab | 1 | 12 | 569 | – | noticeable | Works |
| Papers citing it | 2 | 8 | 17 | – | quick | Rightly off for a reference that is not linked |
| Related papers | 2 | 37 | 959 | – | noticeable | Works; a few works are off the subject |
| Tab | 2 | 228 | 228 | – | fine | Works |

### Settings

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Ctrl+Shift+F while Settings is open | 1 | 2 | 3 | – | quick | Works |
| Escape closes it | 1 | 1 | 4 | – | quick | Works |
| Open again | 1 | 5 | 65 | – | quick | Works |
| Open | 1 | 5 | 76 | – | quick | Works |
| Page: Appearance | 1 | 3 | 3 | – | quick | Works |
| Page: Chat | 1 | 4 | 6 | – | quick | Works |
| Page: Knowledge packs | 1 | 8 | 19 | – | quick | Works |
| Page: Language model | 2 | 7 | 9 | – | quick | Works |
| Page: Page models | 1 | 16 | 19 | – | quick | Works |
| Page: Sources | 1 | 4 | 13 | – | quick | Works |

### Settings: Appearance

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Select App: back | 1 | 35 | 157 | – | fine | Works |
| Select App: dark → light | 1 | 52 | 412 | 56 | noticeable | Works |
| Select Paper: auto → original | 1 | 26 | 26 | – | quick | Works |
| Select Paper: back | 1 | 20 | 35 | – | quick | Works |
| Select Text size: 100 → 90 | 1 | 2 | 2 | 57 | quick | Works |
| Select Text size: back | 1 | 1 | 1 | – | quick | Works |
| Toggle back: Compact layout | 1 | 6 | 46 | 58 | quick | Works |
| Toggle: Compact layout | 1 | 5 | 86 | 109 | quick | Works |

### Settings: Chat

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Toggle back: Check links with the language model | 1 | 2 | 2 | – | quick | Works |
| Toggle back: Understand papers by themselves, in the background | 1 | 2 | 318 | – | noticeable | Works |
| Toggle: Check links with the language model | 1 | 3 | 3 | – | quick | Works |
| Toggle: Understand papers by themselves, in the background | 1 | 4 | 4 | – | quick | Works |

### Settings: Knowledge packs

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Add pack from folder (cancelled) | 1 | 5 | 6 | – | quick | Works |

### Settings: Language model

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Add a server (open) | 1 | 1 | 19 | – | quick | Works |
| Add a server: confirm | 1 | 7 | 2071 | – | slow | Works: a server that is not there shows "Not connected" after 2 s |
| Choose model folder (cancelled) | 1 | 10 | 33 | – | quick | Works |
| Find models | 1 | 6 | 1385 | – | slow | Works |
| Remove server (dummy) | 1 | 2 | 22 | – | quick | Works |
| Search again | 1 | 6 | 45 | – | quick | Works |
| Test again | 1 | 5 | 3050 | – | slow | Works |
| Toggle back: Use the graphics card | 1 | 3 | 26 | – | quick | Works |
| Toggle: Use the graphics card | 1 | 4 | 24 | – | quick | Works |
| Where: API only (back) | 1 | 4 | 1861 | – | slow | Works; summaries are started again (20) |
| Where: Hybrid | 1 | 11 | 159 | – | fine | Works; summaries are started again (20) |
| Where: Local only | 1 | 4 | 76 | – | quick | Works; summaries are started again (20) |

### Settings: Sources

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Toggle back: Look up references online | 1 | 3 | 326 | – | noticeable | Works |
| Toggle: Look up references online | 1 | 1 | 30 | – | quick | Works |

### Setup

| Control | Runs | First change (ms) | Settled (ms) | Longest block (ms) | Speed | Function |
|---|---|---|---|---|---|---|
| Back | 1 | 3 | 6 | – | quick | Works |
| Connect a service | 1 | 2 | 3 | – | quick | Works |
| Dark | 1 | 5 | 8 | – | quick | Works |
| Download a model | 1 | 3 | 10 | – | quick | Works |
| Later | 1 | 1 | 34 | – | quick | Works |
| Light | 1 | 5 | 9 | – | quick | Works |
| Next (Look) | 1 | 2 | 4 | – | quick | Works |
| Next (from AI model) | 1 | 3 | 7 | – | quick | Works |
| Next (from Look) | 1 | 16 | 22 | – | quick | Works |
| Next (from Online sources) | 1 | 7 | 47 | – | quick | **Wrong**: can switch online sources off by itself (12) |
| Next (from Page understanding) | 1 | 13 | 16 | – | quick | Works |
| Next (from Welcome) | 1 | 8 | 16 | – | quick | Works |
| Next with a server that does not answer | 1 | 9 | 2115 | – | slow | Works: says that the model did not answer |
| Next | 1 | 140 | 480 | – | noticeable | Works |
| Night | 1 | 5 | 8 | – | quick | Works |
| OpenAI-compatible | 1 | 2 | 3 | – | quick | Works |
| Sepia | 1 | 6 | 8 | – | quick | Works |
| Start reading | 1 | 4 | 6 | – | quick | Works; the page can name a local model though the API is used (33) |
