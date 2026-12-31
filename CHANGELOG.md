# Changelog

What changed for people who use QuodPaper. The notes of each release are in `docs/releases/`.

## 0.3.2-alpha (not released yet)

### Connections and the map
- **A link needs a reason that holds.** Two papers are joined by a method only when both use it; a paper that only
  names it makes no link. When the text leaves it open, the link is weaker and says *not certain that both papers use
  it*. General words, author roles, funding notes and the name of a section no longer join papers.
- When the model that explains a link says that the quotes do not show it, the link becomes *weak*. When it says so
  twice, that reason is taken off the map, and the link tells you what was set aside. An equation the app has proved is
  only ever doubted.
- **The topics of the map are made anew.** Papers are grouped by what their abstracts are about, so a large library no
  longer falls into one topic. Papers that fit nowhere stay outside.
- **Broad, Medium and Detailed** set how finely the topics are divided. A small library has no such control.
- A connected service gives each topic a better name and a line about it, in the words of your papers. It never decides
  which papers belong together, and nothing of a paper kept offline is sent. Without a service, topics have simple names.
- Discover says rightly what is already in your library, and follows it while it is open. Comments, replies, corrections
  and retractions of a paper are looked for, and shown when they are found.

### Reading and search
- **Abbreviations and symbols**: a meaning is shown only when the paper supports it. A guess made of everyday words, a
  list, or a formula taken for a meaning is gone; the card says *not explained in the paper* instead.
- The card of an equation draws its symbols, in place of raw text such as "h_i".
- **Dragging over an equation** selects the equation and no longer runs to other parts of the page.
- Words with letters such as *ffi* that a PDF prints as one shape are read whole, words broken at the end of a line are
  joined, and most captions no longer stand in the middle of a sentence.
- A search for "100" no longer finds "1000".

### Notes
- **You no longer need to know Markdown.** Buttons below the notes make titles, bold words, lists, to-dos, quotes,
  links, code, tables and formulas, and the signs behind them stay hidden. Typing Markdown by hand still works, and
  *Show Markdown signs* in the *More* menu shows them.
- **Tables are drawn as tables and written in their cells.** Click a cell and type; Tab and Enter go on, and add a row
  at the end. Add, move and delete rows and columns, set a column left, middle or right, or paste cells from a
  spreadsheet.
- **Formulas from pieces to press**, drawn while you write them, with the symbols of the paper. Click a formula to
  change it.
- An empty cell keeps its place, in notes and in the answers of the chat. Before, what stood after it moved under the
  wrong column. Text right below a table is no longer taken for a row of it.
- Cites such as [12] are no longer missing when you look at an earlier version of your notes.

### Table of papers
- **Comparing papers has a page of its own**, made new: a large field for your questions, a clean table whose questions
  and papers stay in sight, and the answer first with its page and quote below. Enter asks all papers at once. Your
  questions stay for the next time.
- *Not stated* is said only when the paper was looked through and does not name it. Before, a paper could hold the
  answer in a passage that nobody looked at. A value without a proof says *not proven*.
- A quote has to name what was asked. When it does not, a second one beside it has to.

### AI and downloads
- **A service no longer reads your whole library unasked.** Before it reads many papers by itself, the app says for how
  many and about how many tokens, and you choose: start, later, or never.
- More open papers can be added from the web: free copies are looked for in more places, also in the open store of
  PubMed Central. When a site refuses, the app says which one and why. It does not get round a refusal.
- Preparing papers is faster: equations are read together, and no pictures are made that nobody looks at.

## 0.3.1-alpha (2026-12-29)

### Equations
- An equation's LaTeX is now checked against the page. *Sure* means that every sign, its place and its letter style
  agree with the PDF; everything else says *Not proven*. An equation on a scanned page is never *Sure*.
- In *Contents → Equations* a small sign beside each number says what is known: a blue tick for *Sure*, an amber
  exclamation mark for one to compare, a grey ring for one that was not read. A press on the sign goes to the equation
  on the page and opens a card with both, one under the other: *On the page*, and *As read* with the formula drawn. You
  see whether they are the same without reading LaTeX.
- **Confirm an equation yourself**: when the page and the reading are the same, press the tick in the bottom row of the
  card. It turns green and the equation says *Confirmed by you*; press again to take it off. It is your word, not a proof
  by the app, so the blue tick of *Sure* and its count stay apart. It holds for exactly that LaTeX and goes when the
  LaTeX changes. No model changes a confirmed equation, copying it brings no warning, and connections use it.
- A right-click on an equation, in the list or on the page: *Compare with the page*, *Edit LaTeX*, *Copy LaTeX* and
  *Enhance*.
- **Edit LaTeX**: correct an equation by hand and see it drawn while you type. It is checked as any other. What is not
  proven is kept and marked *Edited by you*; no model changes it, connections use it, and you can go back to the app's
  reading.
- Equations are read at two picture sizes, and more of them are read right.
- *Contents → Equations* says how many are proven. **Enhance** sends the pictures of the others to a model on a service
  you connected, all at once or one by one, and you can stop it at any time. Before the first picture of a paper is
  sent, the app says where it goes and about how many tokens it takes. A paper that is kept offline is never sent.
  The result is kept, so an equation is paid for once.
- When a model changes the LaTeX and it is still not proven, you see *Before* and *After* and choose.
- The model is tried first on four made-up equations. One that makes mistakes or is too slow never starts by itself.
  You can still press *Enhance all* or enhance one equation with it; a warning stands beside the button.
- **Likely right**, a pale tick between *Not proven* and *Sure*: a model found no difference in two separate looks, and
  the characters of the PDF agree. It is counted apart, copying says nothing more, and your own tick goes over it.
  *Enhance* asks one or two short questions more for it; the number of tokens it names includes them.
- *Not proven* says why in a few plain words: letters that look different from the page, a scan, a sign that differs.
- A font the app does not know no longer keeps an equation from being *Sure*. In such a font a bold letter and a plain
  one are not told apart.
- The letters of the *newtx* and *txfonts* families are known, also Δ and Ω.
- Two letters that look much alike and stand in each other's place, such as *b* and *h*, are now noticed. Such a wrong
  reading could be called *Sure* before.
- A service that was connected before 0.3.1 is offered for equations, and asked about before the first use. *Connect AI*
  is only there when no service is connected.
- *Copy LaTeX* copies at once and then says whether the LaTeX is proven, with a button for what you can do about it.
- The explanation of an equation, and *Continue* in the notes, no longer state a formula that is not proven as a fact.
  They link to the equation on the page.
- Many more displayed equations are found, whole and with their printed numbers, also without the page model: numbers
  at the left, such as `(A.1)`, `(S2)` and `(3a)`, equations without a number, and equations as wide as their column.
  Two equations that stand close together are no longer taken for one, and program code is no longer an equation.
- An equation whose box may hold only a part of it is never *Sure*, and is never sent to a model by itself.
- When many equations were read at once, some were said to be unreadable though nothing was wrong with them, and stayed
  so. They are read now.

### Connections
- Papers are joined by proven formulas, by those a model has looked at and by those you edited or confirmed; any other
  reading of the app that is not proven is not used. A link says when it rests on a formula *read by a model, not
  proven*, *edited by you, not proven* or *confirmed by you*, and the map counts each kind and those left out. With a model that is good enough, and after one yes, up to three equations
  of a paper are enhanced while the map is built.
- The check of a model for equations gives a second answer in Settings: whether it is good enough for connections. For
  that, every equation has to keep its meaning; small faults of style do not count.
- Bold or upright letters, a line under a letter, spaces and stops no longer make or break a link by an equation.

### AI
- **A new page for AI models.** Choose *API*, *Local* or *Hybrid*; each keeps its own choices. Your models are cards that
  say where they run and what they can do. *Local* also has Ollama, LM Studio and a server at home, and never sends
  anything to a service on the internet.
- **Several models in Chat.** Tick the ones you want. The menu in the chat shows only these, and new chats begin with the
  one you chose last. An open chat keeps its model.
- **You see what is wrong with a model.** A small "!" at the model, its tasks and the chat says in plain words whether
  the key was not accepted, the credit is used up, a limit is reached or it does not answer, and what to do.
- **Edit a model.** Change its name, key or address, test it or remove it. A new key replaces the old one only when it
  works, and a kept key is never sent to a new address.
- The setup begins with the same choice of *API*, *Local* or *Hybrid*. *Not now* goes on without AI, and no language model is
  downloaded before you press the button.
- Every other task has one model of its own, or is off. *Use one model for all* sets them in *Local* with one press.
- A model that does not answer is no longer replaced by another one: you see the error.
- Your choices of earlier versions are carried over. If everything ran on Ollama or on a server at home, the page
  now says *Local*.
- *Connect a service* begins with three choices: *Custom key*, *This computer* and *Home server*. *Custom key* has a list
  of providers: OpenRouter, OpenAI, Anthropic, Google Gemini, DeepSeek, Groq and Mistral, with their addresses filled in
  and **Get a key** beside the field. *Other* takes the link of any other one.
- *Connect a service* now does everything with one press, equations too, or *Custom*: each kind of work has a switch, a
  line that says what it does and how much it uses. Services you connected earlier keep your choices.
- Each paper has a limit of tokens, 100,000 at first. Work in the background stops there, and before you go on
  yourself, the app asks.
- **Home server**: use Ollama, LM Studio, llama.cpp or vLLM on another computer at home. Write its address, such as
  `192.168.1.20`; the port is found by itself, or you write it. A key is optional. The way there is not encrypted, so
  the app asks whether you trust the network, and sends nothing from another one. Papers kept offline stay on this
  computer.
- The address, port and key of a connected server can be changed without connecting it again.

### Security
- Keys of services were written in plain text to the app's own event log on your computer. They no longer are, and
  the first start of this version takes the old ones out of the log. Copies and backups of your library may still hold
  them: to be safe, make a new key at your service and delete the old one.
- A server whose name begins with `127.`, such as `http://127.example.com`, was taken for this computer: it could be
  used without encryption, and for papers kept offline. Addresses are now judged as addresses.

### Fixed
- Questions to a table read a number that has a remark beside it, such as "82,000 (broken)". Before, the app said
  that the cells are not numbers, or left those rows out.
- Many more tables are found, also when their caption is below them, when the label stands alone ("TABLE I"), or
  when the page model is not installed. Lines of the caption and of the text around are no longer rows.
- A question to a table always gets an answer in words. What cannot be calculated from the cells, the AI reads from
  the whole table; its numbers are checked, and the window says that it was read and not calculated. When the
  table does not give it, you are told what it gives instead.
- Numbers such as "0.85 (0.80–0.90)", "47 (55%)", "2.4M" and "$12" are read, and a cell such as "<0.001" is no
  longer left out of a largest or a sum without a word.
- Rows that stand close together stay rows, and an interval such as "(0.80, 0.90)" stays in one cell.
- A name printed in the middle of its rows goes with all of them, a heading over several columns covers these, and a
  sentence that names a table ("... is listed in Table 4.") is no longer taken for its title.
- An average, a sum or a largest no longer counts the table's own rows "Average", "SD" or "Total".

## 0.3.0-alpha (2026-12-26)

### Updates
- QuodPaper says when a new version is ready. *Update* downloads it, installs it and starts the app again; your
  library, notes and settings stay as they are. It looks at most once a day, and you can switch that off.
- *Settings → About*: the version, *Check for updates*, what is new, and the links of the project.

### Easier
- Settings open at *AI model*: one card says what answers now, and *Connect a service* takes three small steps:
  the service, its key, its model. *Help* shows where to get a key, for every service.
- A wrong key, no credit, a busy service or a wrong address is said in plain words, with what to do.
- A guide for people who never set up AI: *Help* in Settings, and `docs/guides/set-up-ai.md`.
- *Download a model* in Settings opens that one step, not the whole setup. What is rarely changed is folded away.
- "Set up AI" buttons open the right page of Settings.
- When no AI model is connected, the chat and every other part that needs one says so at once, with a *Connect AI* button.
- The chat panel no longer gets too small to use. When it is narrow, the ways to answer are a menu, so everything fits.

## 0.2.1-alpha (2026-12-25)

### Faster
- Scrolling: fast scrolling drops far fewer frames, and a page seen before is sharp at once. Pages no longer
  blur while they fly by, and every page has the colour of your paper (Sepia, Dark, Night, High contrast)
  from its first picture.
- The map keeps what it worked out, shows its parts as they are made, and no longer shows removed papers.
- *Discover* shows its first works after seconds, not after minutes; the Connected panel, a matrix opened
  again, clicks in the library and changes of the layout answer at once or nearly so.
- References that were looked up are not looked up again each time.

### Fixed
- The chat over the whole library answers; the second half of a question is no longer dropped; the
  explanation of a table sees its cells; AI buttons that gave nothing give a text or say why not.
- AI buttons work when only a model server is set up.
- The setup no longer switches the online sources off.
- Citations of papers with a DOI have their authors and year. "arXiv:1706.03762" is accepted when you add a paper.
- Escape and Tab work in every dialog, keys no longer reach the library behind one, copying says that it
  copied, and a rename can be undone.
- The Zotero sheet opens at once and says that it is looking for Zotero.
- Printing is quick and shows the paper: the print dialog gets the PDF itself, with the chosen pages and
  annotations, instead of a picture of each page. Before, the dialog came after seconds, its preview
  stayed empty for longer, and some sheets were blank. On Linux the desktop's print dialog opens.
- Printing with annotations no longer marks changes as saved in the PDF when they are not.
- Linux: copying something the app has to prepare first (a reference, a figure) starts in the click, as
  the system's web view asks; before, it could be refused.

## 0.2.0-alpha (2026-12-24)

### Added
- From the web (Ctrl+Shift+O) takes a DOI as well as a web address. The paper is found through the
  scholarly sources, its free legal PDF is downloaded and added with its title and authors. When no
  free PDF is known, the app says so and offers the paper's page in the browser.
- First-run setup: theme, AI model, page models and online sources, step by step. It says what a
  small local model can get wrong, and how fast each one would run on this computer.
- Download a local AI model from inside the app: one that suits the computer, or a GGUF link.
- Stop a model download, go on with it later (also after closing the app) or delete it, and delete
  models you no longer want (Settings, or the download in the status line).
- MCP: an agent can search the whole library and gets the paper and page of everything it finds:
  passages, exact words, tables cell by cell, definitions.
- A model on a server is tested once, when you add it: a dot beside it shows that it is being tested,
  is connected or is not, with the reason. Settings the model does not take are left out by themselves.
- The chat's model button lists the models of your servers (a cloud) beside those of this computer
  (a laptop). Picking one there moves the chat alone; other work stays where it goes.
- macOS: the app for Macs with Apple Silicon (macOS 14 or later), with the same engines, local models
  on Apple's graphics, keys in the Keychain and Mac shortcuts. Added to this release on the same day.
- The command line (`ep`) and the MCP server (`ep-mcp`) as an archive beside the installers.
- Linux: keys of AI services are kept in the desktop's keyring. Without a keyring a key is held
  until the app closes, and the app says so.

- The menu of *Understanding papers* in the status line lists the models, as the chat does: pick which
  one reads your papers. Other work stays where it goes.

### Changed
- Understanding papers in the background now really uses your server when you chose one; before, it
  stayed with the local model. All sections of all waiting papers go there together, at most 60 at a
  time and fewer when the server is busy. Papers kept offline are still read on this computer.
- The map is made while your papers are being understood, so it is there when you open it. With a
  server, papers are prepared together instead of one after the other, and the strongest links of
  each paper are explained ahead (at most three short requests a paper, once). Papers still missing
  are read by themselves when the map opens, and it fills up as they come.
- Choosing another model while a paper is being understood takes effect at once: the part that is
  being written is begun again with the new model, and what is done stays. When all work goes to a
  server, the local model leaves the memory. In Hybrid, connections between papers now go to the
  model chosen for understanding papers; before, they always stayed on this computer.
- When online sources are allowed, the references of the paper you open are found and linked by
  themselves: by the most similar title, and only when author and year agree. You can stop it. Each
  reference has a button that opens its page, or a Google Scholar search when none is known.
- Chat has its own button beside Notes at the top of the window; Notes holds only notes.
- The Library shows only its own tools, at the top and with their names: add a PDF, from the web,
  from Zotero, export. The tools of a paper come back when a paper is open, without the buttons that
  add papers (Ctrl+O and Ctrl+Shift+O still do). Ctrl+F in the Library goes to its search.
- Undo, Redo and History are together at the top of the window with a paper open.
- In a small window the tools fold into groups instead of being cut off: one button with an arrow
  opens drawing, marking text, notes, undo and history, or find and split view.
- Settings has a button at the top. The list of commands is in the ⋯ menu (Ctrl+K as before).
- What a chat is about is chosen at its top; the way to answer that is on shows its name.
- Search and chat read a paper in whole pieces: a piece ends with a paragraph where it can, an
  equation stays with the sentences that explain it, and a table is cut between its rows with its
  caption and header kept. Your papers are indexed again once, by themselves, after the update.

### Fixed
- From the web: the link of a paper's page, such as arxiv.org/abs/…, now downloads its PDF. Before,
  the web page itself was saved as the PDF and could not be opened. When a download fails, the window
  stays open and says why in plain words.
- Downloading the free copy of a reference tries the other free copies when the first is refused.
- Without a graphics card, choosing another local model takes effect at once, not at the next start.
- Reference lists are read far better: many more ways of printing names, titles in quotation marks,
  organisations as authors, lists without a heading and entries with a DOI on a line of its own.
- Related papers are shown for every reference: one that no scholarly source knows, such as a web page,
  gets papers on the subject of its title. A reference can also be searched for in Google Scholar.
- The library map and Discover take the colours of a new theme at once.
- More papers get their title from their first page: arXiv's stamp in the margin is no longer taken
  for it, titles in capitals are read, and "Table of contents" is not a title.
- A model download no longer goes on after the app is closed.
- An answer whose values are written as formulas, as many models on a server do, is checked value by
  value. A right answer from a table was marked "Not supported by the passages".
- A click on "Fig. 1" finds the figure when its caption is printed on the page before it or after it,
  as Nature does with a full-page figure. "Extended Data Fig. 1" is found when it is in the PDF.
- Tables: an entry printed over several lines is one row, not a row for each line, also when its
  neighbours stand beside its middle. A table printed sideways on the page is read. Numbers printed
  under each other stay rows of their own.
- A long list in a card on the page (related papers, papers citing it) scrolls inside the card
  instead of running out of the window.
- A pinch on the touchpad zooms the paper and the maps, as far as the fingers spread.
- The whole app no longer moves up and down when a list or a paper is scrolled past its end with a
  touchpad or a finger.
- A server's model has room for the app's short questions to itself, which it often answered too long
  and so lost the whole answer; and when such a question goes wrong, the model still answers from
  what was found.
- When a server fails before the first word of its answer, it is asked once more; a question no
  longer ends without an answer because of one failure.
- Tables whose heading lies over two columns of numbers ("Average annual mitigation" over 2035 and
  2055) are read as two columns, and a row of years names its columns.
- When the rows a question asks about are shown to the model cell by cell, the same table is no
  longer given a second time as a line of numbers.
- "The paper does not say" also when the model answers with the number of another method or about
  another thing than the one asked about.
- Everyday questions ("How does the method work?") no longer wait while a table is looked for.
- An answer that may be missing something says when the tables could not be read, and why.
- *Translate to English* finds the language itself, for about 70 languages, instead of asking the
  model, which could take a French sentence for English. English text is recognised at once.
- Answers cite only passages the model was really shown; the numbers of quick reads, outlines,
  comparison tables, explanations of tables and answers from outside sources are checked by code.
- Stopping a question also stops the work it started; closing the translation card stops the model.
- One damaged page, or one section that cannot be read, no longer loses the whole paper's work.
- A paper whose file changed is read again instead of keeping what the old file said.
- Removed papers that have attachments are deleted properly, and adding the file of a removed paper
  brings it back. Counts and tags leave removed papers out.
- Two programs with one library open (the app and `ep`) keep one unbroken history, and neither
  deletes removed papers while the other may still bring them back.
- The MCP server gives nothing of papers that are kept offline, and only reads the library.
- Connections reads a whole library (not only its first 200 papers), finds names in the plural, and
  asks again when another model is chosen.
- History: two entries of the same moment are both kept, and *Open* goes to the right chat.
- Links: a review keeps what it confirmed when it is stopped or fails; an "OK, but …" of the model
  is not shown as *checked*.
- Search inside a section works. Mentions of "Table II" or "Figure 3-2" are found.
- Corrections of citation links are kept with the library, not in a cache that may be cleared.
- Notes keep the text before a place link when they are exported.
- Tables with a merged heading keep every exported column in place.
- Formulas are drawn the same in notes and answers, also with spaces inside `$$`.
- Tab stays inside an open dialog, and pop-ups close in one way.
- The citation style shown is the one last chosen; *Connected* shows a paper's new title.
- Answers about a table: every number is checked against its own row and column, and so are "not
  given" and "for all models". Needs the page models.
- Tables whose columns are numbered ("Layer 1 2 3") are read with that row as the heading.
- Windows: OCR, page understanding and local AI failed on a computer without the Visual C++
  runtime; the app now brings it.
- Linux: the `.deb` declares everything it needs (`libgomp1`, `libvulkan1`, `curl`).
- Linux: adding a PDF from a web address, and downloading page models.
- A missing `curl` is explained, with how to install it.
- A local model that gave way to another one could start again by itself and keep memory in use.
- A question stopped before its answer began stays in the chat, as stopped.
- The network log now also shows requests to remote AI models and downloads, not only to
  scholarly sources.

### Changed
- Qwen3-4B is now suggested on computers without a graphics card too. It is slower there and needs
  more memory than the small model suggested before, which answered most questions wrongly. An
  order you chose yourself stays.
- Before the chat answers, the app looks the question up in the paper itself: exact words, tables
  cell by cell, computed differences and definitions.
- A library opened by this version cannot be opened by an earlier one (`document.sqlite` is
  version 3).
- The Linux packages no longer hold each llama.cpp library three times.

## 0.1.0-alpha (2026-12-21)

The first public alpha: [release notes](docs/releases/v0.1.0-alpha.md).
