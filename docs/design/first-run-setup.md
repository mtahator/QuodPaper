# Installer and first-run setup

Decided 2026-12-21 (founder): the installer looks like QuodPaper, and the choices (which AI, which
models to download, online sources, theme) are asked step by step on the first start, inside the
app, with the app's own theme.

## Why the choices live in the app, not in the installer

- The installer stays small (about 50 MB) and never fails half-way because a download failed.
- Linux packages (`.deb`, AppImage) have no installer pages; the first-run setup works the same
  on every system.
- Downloads reuse the app's pinned, resumable, SHA-256-checked model download (ADR-007), with
  progress, and every choice can be changed later in Settings.

## Windows installer (NSIS)

| Page | What it shows |
|---|---|
| Welcome | Side image (the Quod mark on the dark theme, the name and the tagline), a short welcome text |
| Licence | Apache-2.0 |
| Folder | Where to install (per user, no administrator rights) |
| Installing | Progress, with the header image (mark and name) |
| Finish | Same side image; "Create desktop shortcut", "Run QuodPaper" |

Images are generated from the brand marks (`hosts/reader/src-tauri/windows/make-images.py`, with `images/brand.py`):
`sidebar.bmp` 164×314 and `header.bmp` 150×57, 24-bit, colours from `docs/brand/README.md` and the
dark theme tokens. The installer no longer asks about the layout model in a message box; the
first-run setup asks instead. The old flag
(`get-layout-model`) is no longer read (install-2026-12-22.md §5).

## First-run setup (the app)

Shown once, on the first start (key `setup.done` in the app's settings), and again from the
command palette ("Run setup again"). A large dialog in the current theme: a step rail on the left
(dots and names), one subject per step, Back / Next, and "Skip setup" at any step.

1. **Welcome.** The mark, "The paper reader that shows its work", three short points (cited
   answers, Explain, Discover).
2. **Look.** Light, Sepia, Dark, Night as four preview cards; a click applies the theme at once.
3. **AI model.** Three cards:
   - *Connect a service*: a key of a provider, a program on this computer, or a server at home (see *Connecting a service*).
   - *Download a model to this computer*: the card names the computer's memory and graphics card
     and lists seven models, smallest first (Qwen3 1.7B, Phi-4 mini, Qwen3 4B Instruct, Qwen3 8B,
     Qwen3 14B, gpt-oss 20B, Qwen3 30B-A3B Instruct; GGUF, Apache-2.0 or MIT, each pinned to a
     revision and its SHA-256). Each says how it would run here: *fast on the graphics
     card*, *fast enough* (under 1.5 GiB, on the processor), *runs, but slowly*, or *too big*. A model needs about
     its size, a fifth more for the conversation and half a gigabyte for the runtime; it is
     fast when that fits in 90 % of the card's memory, and at all when it fits in that plus 70 %
     of the computer's. The largest that is fast is suggested, but from 16 GB of memory never one smaller than
     Qwen3 4B Instruct, the model measured to answer right (`docs/accuracy.md`). The rating is about
     speed and memory, never about the quality of the answers. *A model of your own* takes an
     https link to one `.gguf` file; it has no known checksum, so it is kept only when it begins
     as a GGUF file does. Models go into the app's models folder, which is then searched.
   Since 2026-12-29 the step begins with how AI runs, *API*, *Local* or *Hybrid*, as on the page *AI model*: *API* goes
   to the key, *Local* offers a download, a program on this computer or a server at home, *Hybrid* asks for both, one
   after the other. Nothing is downloaded before its button is pressed.
   - *Not now*: the app works without AI; chat and Explain say how to add one.
4. **Page understanding.** Checkboxes with sizes: the layout model (figures, tables, equations,
   78 MB, on by default) and equations as LaTeX (optional). OCR for scanned pages (English) is
   already included.
5. **Online sources.** One switch: allow scholarly lookups (OpenAlex, Semantic Scholar, arXiv,
   Crossref, Europe PMC) for references, citing works and Discover. Off by default; nothing about
   the papers is sent, only titles and identifiers.
6. **Ready.** A summary of what is being downloaded, with live progress; "Open a paper" and
   "Start reading". Downloads go on in the background; the status line shows them.

The dialog reads only from existing commands (`inference.add_server`, `inference.add_folder`,
`knowledge.set_network`, `model_fetch`), plus three new host commands: `llm_offer` (the models, the
memory and the graphics card, asked of the llama.cpp build), `fetch_llm` (one offered model, with
the same checked download as the page models) and `fetch_llm_url` (a link of the user's own).

## Connecting a service

The setup and Settings → AI model use the same part (`ui/reader/src/shell/ConnectService.tsx`), for a
person who never saw an API (founder request, 2026-12-26). The guide is in the app and in
`docs/guides/set-up-ai.md`.

1. **Service.** Three rows (founder, 2026-12-29: with a tile for each service, nobody found OpenRouter): *Custom key*,
   *This computer* (Ollama or LM Studio) and *Home server* (`home-server.md`).
2. **Key.** *Custom key* has a list of providers, *Other* first; none is chosen beforehand, and *Continue* without one
   says so. The address of a known provider is filled in and not shown; *Other* asks for its link. *Get a key* opens the
   provider's own key page. A typed key goes away when another provider is chosen, so it is never sent to the wrong one.
   Then one field, *Show* and *Help*. *Help* lists every service alike, none chosen beforehand; the one
   the person picks shows its link and its short steps. Nothing of this stands in the page itself.
   *Continue* tries the key by asking the service for its models.
3. **Model.** Chosen from that list (typed, when the service has none). *Connect* asks one test
   question; only a model that answered is used.

- A refusal is said in plain words with what to do, the service's own words small below it.
- Going back or leaving before the end removes the unfinished server, so nothing is left over.
- The setup gives the service every kind of work, equations too, and says that pictures of equations are sent. In Settings
  the person sees and chooses it:
  *Everything* is chosen beforehand only where no other model is set up; else nothing is, so no work moves unasked.
- A model that does not belong to the current mode changes the mode (`plan-0.3.1.md`, *The main AI page*).
- *Add a model → This computer → Download a model* in Settings opens the setup at its AI step alone; nothing else is asked or downloaded.

## Downloads

Every model download, a page model or a language model, is in one list: how far it is, *Stop*,
*Continue* and *Delete*. The list is in the last step of the setup, in Settings (AI model, and
Figures and scans) and behind the download in the status line.

- One download runs at a time; the others wait and can be stopped too.
- *Stop* keeps what is there (a `.part` file) and *Continue* goes on from it, also after the app was
  closed. Closing the app stops a download. None begins again by itself.
- *Delete* removes what an unfinished download left.
- A language model in the app's own `models/llm` folder can be deleted in Settings, after a question
  that says how much space it frees. Models in other folders are the person's and have no such button.

The host commands are `stop_download`, `discard_download`, `unfinished_downloads` and `remove_llm`
(`hosts/reader/src-tauri/src/downloads.rs`); the queue is `ui/reader/src/downloads/queue.ts`.

## Small models

A model small enough for a personal computer can get difficult ideas wrong. The app says so once,
where a model is chosen: in the setup as soon as a local model is picked, and in Settings → AI
model. Answers carry no such warning. Numbers are checked by code against the paper; meaning is not
checked yet. Reading, search, outlines, notes, pins and references never need a model.
