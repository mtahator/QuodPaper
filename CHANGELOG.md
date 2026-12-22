# Changelog

What changed for people who use QuodPaper. The notes of each release are in `docs/releases/`.

## Unreleased

### Added
- First-run setup: theme, AI model, page models and online sources, step by step. It says what a
  small local model can get wrong, and how fast each one would run on this computer.
- Download a local AI model from inside the app: one that suits the computer, or a GGUF link.
- MCP: an agent can search the whole library and gets the paper and page of everything it finds:
  passages, exact words, tables cell by cell, definitions.
- The command line (`ep`) and the MCP server (`ep-mcp`) as an archive beside the installers.
- Linux: keys of AI services are kept in the desktop's keyring. Without a keyring a key is held
  until the app closes, and the app says so.

### Fixed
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
- The Linux packages no longer hold each llama.cpp library three times.

## 0.1.0-alpha (2026-12-21)

The first public alpha: [release notes](docs/releases/v0.1.0-alpha.md).
