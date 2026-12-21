# QuodPaper

**A local-first reader for scientific papers.** Read, mark up and understand PDFs on your own computer, with AI that runs locally and always shows where in the paper an answer comes from.

> **Status: alpha, Windows only.** It is used daily by its author, but expect rough edges. macOS and Linux are planned.

## What it does
- **Reading:**
  - tabs, smooth scrolling and zoom;
  - outline, find and links;
  - light, dark and night themes, with the paper's own colours kept;
  - focus mode.
- **Annotations:**
  - highlight, comment, draw, undo and redo;
  - saved into the PDF so they open in Acrobat;
  - your original file is never changed.
- **Notes:**
  - Markdown notes per paper;
  - formulas drawn as you write;
  - links to the exact place in the paper;
  - AI "Continue" on request (Ctrl+J).
- **Document intelligence:**
  - figures, tables and equations recognised on the page;
  - equations as LaTeX;
  - OCR for scanned pages, offline.
- **Explain:** right-click a term, a paragraph, a figure, a table or an equation for a short explanation, checked against the paper.
- **Chat with your papers:**
  - ask one paper, all open papers or your library;
  - every answer cites the passages it used, and a click opens the page and marks the passage;
  - when the papers don't say, it says so.
- **References:**
  - every reference and citation card;
  - papers citing this one and related papers, from public scholarly sources, only when you allow it;
  - where a term is used, with definitions first.
- **Connections:**
  - a 3D map of your own library;
  - Discover, which follows a paper's references and citations.
- **History:** a record of every question, answer, explanation and annotation change, which you can correct or delete.
- **For tools and agents:**
  - a command-line tool (`ep`, crate `ep-cli`);
  - an MCP server (`hosts/mcp`).

## Private by default
- **Local:**
  - your papers, notes and annotations stay on your computer;
  - AI runs on local models through llama.cpp.
- **Online only when you allow it:**
  - scholarly lookups (OpenAlex, Semantic Scholar, arXiv, Crossref, Europe PMC);
  - web sources in chat;
  - remote models.

  Each is switched on in Settings, and every network request is logged there.
- **Pinned:** every native library and model is pinned by its SHA-256 hash.

## Requirements
- Windows 10 or 11, 64-bit.
- 16 GB RAM.
- A graphics card is optional. With a 4 GB GPU, local models answer in seconds; on the processor alone they are slower.
- Local AI needs a GGUF model, for example Qwen3-4B. The app finds models in a folder you choose.

## Install
Download the installer from [Releases](https://github.com/mtahator/QuodPaper/releases) and run it. The installer is not code-signed yet, so Windows SmartScreen may warn you: choose **More info → Run anyway**.

## Build from source
Contributors: see [CONTRIBUTING.md](CONTRIBUTING.md) for the toolchain, the checks and how to run the app. In short:
```powershell
cargo xtask fetch-natives
pnpm install
pnpm --filter @electropaper/reader-host tauri build
```

## How it is built
- **Rust workspace:** engines with stable, versioned contracts (document, workspace, inference, knowledge, understanding, publishing, connections) and hosts on top (Reader, CLI, MCP).
- **Desktop app:** Tauri and SolidJS.
- **Deterministic first, model last:** PDFium, ONNX layout and OCR models, and Tantivy search do the work; the language model is asked only when needed.

Design records are in [docs/adr](docs/adr), and the map of the code in [docs/project-map.md](docs/project-map.md).

## Licence
- **Licence:** Apache-2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).
- **Not licensed:** the names "QuodPaper" and "QuodLab".
- **Fixtures** keep their own licences ([fixtures/README.md](fixtures/README.md)).
- **Paid parts:** team, lab and organisation features are planned as a separate commercial product, QuodLab, built on this open core.
