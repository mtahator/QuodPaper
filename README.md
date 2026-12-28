<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/quod-lockup-horizontal-dark.svg">
    <img alt="QuodPaper, an AI PDF reader for research papers" src="docs/brand/quod-lockup-horizontal-light.svg" width="300">
  </picture>
</p>

<h1 align="center">The paper reader that shows its work</h1>

<p align="center">
  <b>QuodPaper</b> is an open-source AI PDF reader for research papers.<br>
  Chat with one paper or your whole library, and every answer cites the page it came from.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue"></a>
  <img alt="Platform: Windows, macOS and Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-0078D4">
  <img alt="Status: alpha" src="https://img.shields.io/badge/status-alpha-orange">
  <a href="https://github.com/mtahator/QuodPaper/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/mtahator/QuodPaper/actions/workflows/ci.yml/badge.svg"></a>
</p>

<p align="center">
  <a href="https://quodlab.dev/"><b>quodlab.dev</b></a><br>
  <a href="https://quodlab.dev/#get"><b>Download for Windows, macOS and Linux</b></a> ·
  <a href="#chat-with-your-papers-every-answer-cites-its-page">See the AI chat</a> ·
  <a href="#use-any-ai-model-cloud-or-local">Use any AI model</a> ·
  <a href="#contributing">Contribute</a>
</p>

QuodPaper reads scientific papers with you. Ask a question and each point of the answer links to the page it comes from; one click opens the passage, marked. When the papers don't say, it is built to tell you so. Double-click any term, equation or figure for a short explanation in place. Pin figures and tables from several papers while you read, and follow the citation trail into the literature around a paper. It works with OpenAI, Anthropic, Ollama, any OpenAI-compatible server, or a model on your own computer.

> [!NOTE]
> **Alpha, for Windows, macOS and Linux.** Early but usable, and used every day by its author on Windows. The macOS version is new and tested only by machines so far: please [report](https://github.com/mtahator/QuodPaper/issues) what you find.

## Chat with your papers. Every answer cites its page.

![QuodPaper AI chat about a research paper: each point of the answer carries page citations, and the cited passage is marked on the page](docs/images/readme/chat.png)

1. **Ask** one paper, all open papers, or your whole library, in plain language.
2. **Check** each point of the answer: it carries page chips for the passages it stands on.
3. **Click** a chip and the paper opens on that page with the passage marked.

A citation always leads to a real passage of your paper, and numbers are checked against the text and, with the page models, against their own row and column of the table. When the papers don't answer, QuodPaper is built to say so instead of guessing. It still makes mistakes, more with small models: [what we measured](docs/accuracy.md).

### AI that shows its work, everywhere in the app

- **Chat** with one paper, all open papers, or the whole library, cited to the page.
- **Explain** any word, sentence, figure, table or equation in place, grounded in the paper, with **Simpler** and **Deeper**.
- **AI outline** of the paper beside its own sections.
- **Continue** writing in your notes on request (Ctrl+J).
- **Discover** groups related work by topic and says why each work is linked.
- **History** keeps every question, answer and explanation, so you can check, correct or delete any of them.

<table>
  <tr>
    <td width="33%" align="center"><a href="#pin-figures-and-tables-from-several-papers"><img src="docs/images/readme/pins.png" alt="Figures and tables from two research papers pinned in a floating window"></a><br><sub><b>Pin</b> figures and tables from several papers</sub></td>
    <td width="33%" align="center"><a href="#explain-any-term-figure-or-equation-in-place"><img src="docs/images/readme/explain.png" alt="An AI explanation of a term shown beside the paper"></a><br><sub><b>Explain</b> anything in place</sub></td>
    <td width="33%" align="center"><a href="#discover-related-papers-and-citations"><img src="docs/images/readme/discover.png" alt="Citation map of the works a paper cites and the works citing it"></a><br><sub><b>Discover</b> the literature around a paper</sub></td>
  </tr>
</table>

## Pin figures and tables from several papers

Click "Fig. 1" or "Table 2" in the text and it opens on the spot, no scrolling back. Pin it, and it floats beside the page while you keep reading, even after you switch papers. Put a figure from one paper next to a results table from another and compare them directly. Resize, zoom or fold the window away.

![A floating window holding a figure and tables pinned from two research papers, over the page being read](docs/images/readme/pins.png)

## Explain any term, figure or equation in place

Double-click a term, or select a sentence, figure, table or equation. A short explanation appears right beside it, grounded in the paper and linked to the page it relies on. **Simpler** or **Deeper** changes the level.

![Explain: a selected term in a research paper with a short AI explanation beside it, citing the page it relies on](docs/images/readme/explain.png)

## Discover related papers and citations

Discover follows a paper's references and the works that cite it, groups them by topic and colours them by kind: simulation, experiment, theory, review. Pick a work to see why it is linked, then keep walking from it. A literature review starts from one paper instead of twenty tabs. Lookups use OpenAlex, Semantic Scholar, arXiv, Crossref and Europe PMC.

![Discover: a citation map of the works a paper cites and the works citing it, grouped by topic and coloured by kind of study](docs/images/readme/discover.png)

## Read two papers side by side

Split the view to read two papers at once, or two places in the same paper: the method and its results, the theorem and its proof.

![Two research papers open side by side in split view](docs/images/readme/side-by-side.png)

## Markdown notes linked to the page

Notes next to every paper. Formulas render as you type, and quotes link back to their exact place. Highlight in five colours. Annotations are saved into the PDF, so they open in any reader, and your original file is never changed.

![Markdown reading notes with a rendered formula beside a paper with highlights](docs/images/readme/notes.png)

## A map of your library

The library map places your papers by topic and links papers that share a method or an equation, with the shared methods listed alongside.

![Library map: research papers grouped by topic and linked by shared methods and equations](docs/images/readme/library-map.png)

Click a link to see what two papers share and why they connect, with the sentences it rests on. The map is prepared while your papers are read, so it is usually there when you open it.

![A link of the library map: the methods two papers share, and a short explanation with quotes and page numbers](docs/images/readme/library-map-link.png)

## Light, sepia, dark and night themes

Read in the light that suits you, with the option to keep the paper's own colours. Focus mode hides everything but the page.

![One page in the light, sepia, night and dark themes, side by side](docs/images/readme/themes.png)

<table>
  <tr>
    <td align="center"><img src="docs/images/readme/theme-light.png" alt="QuodPaper light theme" width="400"><br><sub>Light</sub></td>
    <td align="center"><img src="docs/images/readme/theme-sepia.png" alt="QuodPaper sepia reading theme" width="400"><br><sub>Sepia</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/images/readme/theme-dark.png" alt="QuodPaper dark theme" width="400"><br><sub>Dark</sub></td>
    <td align="center"><img src="docs/images/readme/theme-night.png" alt="QuodPaper night theme" width="400"><br><sub>Night</sub></td>
  </tr>
</table>

## Use any AI model, cloud or local

Connect the model you already use: **OpenAI**, **Anthropic**, **Ollama**, or any **OpenAI-compatible** server such as vLLM, LM Studio or your university's endpoint. The server may also stand on another computer of your home network. Or run a GGUF model on your own computer through llama.cpp, with no account.

New to this? [How to set up AI](docs/guides/set-up-ai.md) shows it step by step, with where to get a key.

Your papers, notes and annotations are kept on your computer, not on a QuodPaper server. Remote models, web sources and scholarly lookups are each switched on in Settings, and every request QuodPaper makes to the network is logged where you can see it. Once a day it asks GitHub for the list of versions, which sends nothing about you and can be switched off in Settings → About.

## Also inside

- **Figures, tables and equations** recognised on the page, equations as LaTeX that says whether it is proven against the page, and offline OCR for scanned PDFs (English, about 11 seconds a page).
- **Adding papers:** a PDF, a DOI, a paper's web page, or your Zotero library.
- **References:** a card for every citation, plus papers that cite this one.
- **Terms:** see where a term is used across the paper, with its definition first.
- **Annotations:** highlight, underline, comment and draw, with undo and redo.
- **Reading:** tabs, outline, find, links, smooth zoom and focus mode.

## For tools and agents: CLI and MCP server

- **`ep`**, a command-line tool to import, search and query your papers from scripts.
- **An MCP server** (`ep-mcp`), so AI agents and assistants can search your whole library: passages, exact words, tables and definitions, each with its paper and page.

They are not part of the installer: get `QuodPaper-tools_…` beside the installers in [Releases](https://github.com/mtahator/QuodPaper/releases).

## Download and install

Download the latest version from [quodlab.dev](https://quodlab.dev/#get):

- **Windows 10 or 11:** run `QuodPaper_…_x64-setup.exe`. The installer is not code-signed yet, so SmartScreen may warn you: choose **More info → Run anyway**.
- **Mac with Apple Silicon (M1 or later), macOS 14 or later:** open `QuodPaper_…_aarch64.dmg` and drag QuodPaper to Applications. The app is not notarised by Apple yet, so the first time macOS refuses to open it: open **System Settings → Privacy & Security**, scroll down and choose **Open Anyway**. Once is enough.
- **Debian or Ubuntu:** `sudo apt install ./QuodPaper_…_amd64.deb`
- **Any Linux:** make `QuodPaper_…_amd64.AppImage` executable and run it. Downloads inside the app need `curl`.

**Requirements:** a 64-bit system with 16 GB RAM (on a Mac, Apple Silicon; local models use its graphics through Metal). For AI, a model server you connect or a local GGUF model (for example Qwen3-4B). A GPU is optional: Qwen3-4B took about 20 to 30 seconds an answer with 4 GB of VRAM, and 35 to 45 without. With 8 GB RAM, which we have not tested, connect a model server: models small enough to fit easily [answer badly](docs/accuracy.md).

## Roadmap

- Code-signed packages for Windows and macOS
- Team, lab and organisation features in **QuodLab**, a separate commercial product built on this open core

## Contributing

Contributions are welcome. Outside pull requests need a signed contributor licence agreement (CLA), so please open an issue first. [CONTRIBUTING.md](CONTRIBUTING.md) covers the toolchain, the checks and how to run the app.

<details>
<summary><b>Build from source</b></summary>

```powershell
cargo xtask fetch-natives pdfium onnxruntime llama-cpp-vulkan vc-runtime    # native libraries (SHA-256 pinned); on macOS: pdfium onnxruntime llama-cpp-metal
cargo xtask fetch-models                        # the OCR models that ship with the app
pnpm install
pnpm --filter @quodpaper/reader-host dev        # run with the UI dev server
pnpm --filter @quodpaper/reader-host bundle     # installer (Windows), .deb and AppImage (Linux) or .dmg (macOS) in target/release/bundle/
```

What you need first (Rust, Node, pnpm, the MSVC Build Tools, the Linux packages or Apple's command line tools) is in [CONTRIBUTING.md](CONTRIBUTING.md#what-you-need-to-build).

</details>

<details>
<summary><b>How it is built</b></summary>

- **Rust workspace:** engines with stable, versioned contracts (document, workspace, inference, knowledge, understanding, publishing, connections) and hosts on top of them (Reader, CLI, MCP).
- **Desktop app:** Tauri and SolidJS.
- **Deterministic first, model last:** PDFium, ONNX layout and OCR models and Tantivy search find the passages; the language model only writes the answer, which is why every point can name its page.
- **Pinned dependencies:** every native library and model is pinned by its SHA-256 hash.

Design records are in [docs/adr](docs/adr); the map of the code is in [docs/project-map.md](docs/project-map.md).

</details>

## License and credits

- **Code:** Apache-2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). The QuodPaper and QuodLab names and logos are not covered by the licence.
- **Fixtures** keep their own licences ([fixtures/README.md](fixtures/README.md)).
- **Screenshots:** the pages shown are from open-access papers from arXiv, each under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) by its authors: [2111.12066](https://arxiv.org/abs/2111.12066), [2609.35538](https://arxiv.org/abs/2609.35538), [2207.11567](https://arxiv.org/abs/2207.11567), [2304.11247](https://arxiv.org/abs/2304.11247), [2311.07440](https://arxiv.org/abs/2311.07440) and [2401.11616](https://arxiv.org/abs/2401.11616). The library map also names other papers; one picture quotes [2010.08895](https://arxiv.org/abs/2010.08895) and [2111.03794](https://arxiv.org/abs/2111.03794).

<p align="center"><sub>∎</sub></p>
