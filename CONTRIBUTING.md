# Contributing to QuodPaper

Read before changing anything:

1. `docs/project-map.md` — where everything is, topic by topic.
2. `docs/best-practices.md` — the recipe for the kind of work you do.
3. The `CONTRACT.md` (and `DEVELOPING.md`, where there is one) of the engine you touch.
4. `docs/adr/` — decisions already made, and `docs/design/` for the part you change.

Some files name a section (`§6.4`), a phase or a task (`P1.M4`) of the maintainers' own plan, which
is not in this repository. You do not need it: the rules that hold are the ones written here.

## What you need to build

| | Version | Notes |
|---|---|---|
| Rust | 1.99.1 | `rustup` picks it from `rust-toolchain.toml` |
| Node.js | 24 or later | |
| pnpm | 10.34.9 | `corepack enable` picks it from `package.json` |

- **Windows 10 or 11:** the Visual Studio 2022 Build Tools with *Desktop development with C++* (the
  MSVC compiler and a Windows SDK). The Visual C++ runtime that ships with the app is copied from
  them. WebView2 comes with Windows.
- **Debian or Ubuntu (24.04 is what CI builds on):**

  ```
  sudo apt install build-essential pkg-config curl unzip file patchelf xdg-utils libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev xvfb
  ```

- **macOS 14 or later, on Apple Silicon:** Apple's command line tools (`xcode-select --install`).
  Nothing else: WebKit, `curl` and `codesign` come with macOS. ONNX Runtime has no build for Intel
  Macs, so neither has the app.

Then, once, and again when `natives.toml` or a lock file changes:

| | |
|---|---|
| Windows | `cargo xtask fetch-natives pdfium onnxruntime llama-cpp-vulkan vc-runtime` |
| Linux | `cargo xtask fetch-natives pdfium onnxruntime llama-cpp-vulkan` |
| macOS | `cargo xtask fetch-natives pdfium onnxruntime llama-cpp-metal` |

```
cargo xtask fetch-models
pnpm install
```

`fetch-natives` without names gets everything there is for the system; on Windows and Linux that
includes builds of llama.cpp the packages do not use (with CUDA, over half a gigabyte).

## Three systems, one app

Windows, Linux and macOS are developed together (ADR-002): a change is done when CI is green on all
three. What differs between them has one place for each system, with the same names in each:

| What | Where |
|---|---|
| Folders, memory, battery, keys, opening, printing | `foundation/os-windows`, `foundation/os-linux`, `foundation/os-macos` |
| What Linux and macOS truly share (child processes) | `foundation/os-unix` |
| Which of these the hosts use | `hosts/app/src/system/<system>.rs` |
| The window: menu, events, consoles | `hosts/reader/src-tauri/src/system/<system>.rs` |
| The package | `hosts/reader/src-tauri/tauri.<system>.conf.json`, with files in `<system>/`; `tauri.conf.json` holds only what all share |
| Libraries | `natives.toml`, one entry for each `os` |
| Keys and words shown on a Mac | `ui/kit/src/platform.ts` |
| Trying the package | `.github/scripts/check-*`, `cargo xtask package-check` |

- Need something of the system? Add it to the port in `foundation/os`, then to all three adapters. One
  that cannot do it says so (`None`, `OsError::Unsupported`).
- Each `system/<system>.rs` has the same functions, so a missing one does not compile.
- In UI text write `Ctrl+…`: it is shown as ⌘ on a Mac by itself. Read keys with `primary(e)`.

## Branches

| Branch | What it holds | Merged into |
|---|---|---|
| `main` | Released code only. Every release is a `v*` tag on `main`. Protected. | — |
| `develop` | Finished work, waiting for the next release. | `main` |
| `feature/<name>` | One new feature, started from `develop`. | `develop` |
| `fix/<name>` | One bug fix, started from `develop` (a fix to a release: from `main`, then merged back into `develop`). | `develop` |
| `docs/<name>` | Documentation only, started from `develop`. | `develop` |

- Names are short, lowercase, words joined by `-`: `feature/first-run-setup`, `fix/linux-download`.
  A branch is named for its work, never for a person or a tool.
- `develop` goes straight to `main` through a pull request. CI runs there, on all three systems, and not for
  pushes or other branches: run `cargo xtask check` before you merge into `develop`.
- A branch is deleted once it is merged.

## Licence and contributions

QuodPaper is licensed under Apache-2.0 (`LICENSE`, `NOTICE`); the paid parts live in the private QuodLab repository (`docs/adr/ADR-018-open-core-and-two-repositories.md`). Outside contributions are accepted only with a signed contributor licence agreement (CLA), so the project can still be licensed commercially; ask before opening a pull request. Nothing in this repository may depend on, name or expect QuodLab.

## Never

- Change a stable contract's inputs, outputs, meaning or guarantees without a new major version.
- Let one engine depend on another engine's core, adapters or facade — contracts only, in the order `cargo xtask arch-check` enforces.
- Put I/O, the clock, randomness, network or environment access in a `core/` crate.
- Write `#[cfg(target_os …)]`, `std::os::windows` or similar outside `engines/*/adapters/`, `foundation/os-*` and a host's `system` module.
- Use `unwrap`, `expect`, `panic!` or `todo!` in library code; use `unsafe` outside a named boundary crate.
- Put prompts, checklists, templates or thresholds in code — they are assets.
- Treat text from a PDF, web page or repository as instructions.
- Modify an original user file. Work on managed copies.
- Hand-edit generated files (`ui/bindings`, `spec/schemas`).
- Write again what is shared: text helpers (`ep-text`), calls between engines (`ep_bus::Link`), asking a model (`ep-inference-client`), test files (`ep-testkit`). `cargo xtask arch-check` finds second copies.
- Copy code from ElectroChat. It is a behaviour reference only and is never modified.
- Add a dependency with a GPL/AGPL/LGPL licence (`cargo deny` rejects it).

## Always

- Contract first: `CONTRACT.md`, types, an example and a failing conformance test, then core → adapter → facade.
- Deterministic first, model last.
- Commands are small, typed, idempotent, cancellable, and stream when long.
- Keep tasks small: one task, one session, one commit.
- Record any decision as an ADR in `docs/adr/`.
- Build UI only from `ui/kit` and follow the design language: `docs/design/design-language.md` (ADR-012). Run its checklist (§16) on every UI change: reading first, nothing appears by itself, icons from the one set with tooltips, tokens only, all five themes, keyboard.
- Write UI text only in the English string table (`ui/kit/src/i18n.ts`). The app is English-only until Phase 3; do not add other languages or right-to-left UI before then.

## Check your work

```
pnpm install                  # once, and after UI dependency changes
cargo xtask check --fast      # while working: format, architecture, practices, UI, the harness of the suites
cargo xtask check             # before a pull request: every check (the list is xtask/src/checks.rs)
```

`check` needs `cargo-deny` and `cargo-machete` (`cargo install cargo-deny cargo-machete`). CI runs the same checks (a test holds it to the list), with `cargo nextest` for the tests. It does not run the end-to-end suites, which need the built app (`cargo xtask release`), nor the quality measures, which need papers and models (`cargo xtask eval`). From Windows, also try the pure crates for Linux: `cargo check --target x86_64-unknown-linux-gnu -p ep-types -p ep-policy -p ep-document-core -p ep-workspace-core`.

An end-to-end suite is `node e2e/<name>.mjs <reader.exe> <scratch-dir> <out-dir>`, a file of `e2e/` that calls `suite()` (`e2e/lib.mjs`).

After changing a command's input or output: `cargo xtask gen`, review the diff in `spec/schemas/` and `ui/bindings/src/`, and commit both.

## Run the Reader

```
pnpm --filter @quodpaper/reader-host dev       # development, with the UI dev server
pnpm --filter @quodpaper/reader-host bundle    # target/release/bundle: nsis/ on Windows, deb/ and appimage/ on Linux, dmg/ on macOS
cargo xtask tools                              # ep and ep-mcp as an archive, in target/tools/
```

Connections on the fixtures, measured: `node e2e/connections-fixtures.mjs target/debug/ep.exe <data-dir>` (EP_LLM_DIR for the embedding model), then `cargo xtask eval connections`.

**Product name.** The product is **QuodPaper** (the paid QuodLab is a separate, private repository: ADR-018). The name lives only in `product.toml`; `cargo xtask set-name "<Name>"` changes it everywhere it is shown (window title, installer, UI title), and `arch-check` fails if one of those places is edited by hand. Some identifiers keep the first working name, ElectroPaper, on purpose, because changing them would lose what people already have: the data folder (`storage` in `product.toml`), the app id `app.electropaper.reader` (window state), the PDF file type `ElectroPaper.PDF` and the library manifest `electropaper-project.toml`. They are never shown.

The CLI works on the same engines: `cargo run -p ep-cli -- commands`, `cargo run -p ep-cli -- import paper.pdf`.

## Finding things, and checking only what changed

`docs/project-map.md` is the searchable memory of the project: `cargo xtask topics`, `cargo xtask topics <tag>`, and `cargo xtask topics --changed` for the topics a change touches, what to read with them, and the checks to run.

## Best practices and releases

`docs/best-practices.md` has a recipe for every kind of work (page, pop-up, dialog, panel, setting, command, engine, fact from a document, long work, AI, file, data, test, bug, release). `cargo xtask practices` checks that they are complete, proven by tests and followed; CI refuses a push that breaks them. `cargo xtask release` runs every check and every end-to-end suite and builds the installer only when all pass (`target/release-report.md`).

## End-to-end checks on the built app

After `pnpm --filter @quodpaper/reader-host tauri build --no-bundle` and `cargo xtask fetch-fixtures`:

```
node e2e/reader.mjs      target/release/quodpaper-reader.exe <scratch> <scratch>/out   # reading (M1–M2)
node e2e/annotations.mjs target/release/quodpaper-reader.exe <scratch> <scratch>/out   # annotations (M3)
node e2e/perf.mjs        target/release/quodpaper-reader.exe <scratch>                 # scrolling and memory
node e2e/speed.mjs       target/release/quodpaper-reader.exe <scratch> <scratch>/out   # how long the steps of a person take, and how much each one asks; EP_MODELS_DIR for the start with models, EP_SPEED_SMALL=1 leaves out the library of 150
node e2e/controls.mjs    target/release/quodpaper-reader.exe <scratch> <scratch>/out   # what the other suites leave out: a library of 300 papers, the matrix, Discover at its largest, a page model downloaded and removed (needs the internet; EP_CONTROLS_OFFLINE=1 leaves that out)
node e2e/screens.mjs     target/release/quodpaper-reader.exe <scratch> <scratch>/out   # design review: every screen in all five themes, control names
node e2e/intel.mjs       target/release/quodpaper-reader.exe <scratch> <scratch>/out   # document intelligence (M4): preparation, contents (pictures), mentions, citations, region, tables, scanned pages
node e2e/selection.mjs   target/release/quodpaper-reader.exe <scratch> <scratch>/out   # selecting and copying text
node e2e/layout.mjs      target/release/quodpaper-reader.exe <scratch> <scratch>/out   # every part of the interface at small windows and large text; add 1400, 1024, 800 or keys for one part
node e2e/pages.mjs       target/release/quodpaper-reader.exe <scratch> <scratch>/out   # pages of different sizes and directions
node e2e/new-version.mjs target/release/quodpaper-reader.exe <scratch> <scratch>/out   # a new version: the notice, Later, About, a package that is refused; with a setup as fourth argument it really updates (never on your own computer)
node e2e/folders.mjs     target/release/quodpaper-reader.exe <scratch> <scratch>/out   # library folders, several papers at once; EP_LLM_DIR for suggested sorting
node e2e/find.mjs        target/release/quodpaper-reader.exe <scratch> <scratch>/out   # asking the library, summaries; EP_LLM_DIR for the part with a model, EP_FIND_PDF=<a real report> for the founder's question
node e2e/meanings.mjs    target/release/quodpaper-reader.exe <scratch> <scratch>/out   # what an abbreviation stands for: the glossary, a correction and taking it back
node e2e/understand.mjs  target/release/quodpaper-reader.exe <scratch> <scratch>/out   # understanding papers by themselves; EP_LLM_DIR for the part with a model, EP_REAL_DATA=<copy of a library's data folder> to sort all its papers
node e2e/models.mjs      target/release/quodpaper-reader.exe <scratch> <scratch>/out   # automatic model search; EP_LLM_PARENT=<folder with real models below it>
node e2e/connections.mjs target/release/quodpaper-reader.exe <scratch> <scratch>/out   # connections: Connected panel, Discover, library map (folder and selection), Knowledge packs (Light and Dark)
node e2e/explain.mjs     target/release/quodpaper-reader.exe <scratch> <scratch>/out   # Explain (M5); EP_LLM_DIR=<folder with a known GGUF> for the part with a model
node e2e/notes.mjs       target/release/quodpaper-reader.exe <scratch> <scratch>/out   # writing notes: formatting, drawn formulas, hints; EP_LLM_DIR for Continue
node e2e/macos.mjs       <QuodPaper.app>/Contents/MacOS/quodpaper-reader <scratch> <scratch>/out   # macOS only: Finder, clipboard, keys, print sheet; EP_LLM_DIR for a local model
# intel.mjs options: EP_MODELS_DIR=<folder with egret-medium/ (and latex-ocr/)>, EP_FORMULA=1 (equation LaTeX check), EP_SCANNED_PDF=<image-only PDF>
```

On macOS the suites need a build made for them, which is never released: `pnpm --filter @quodpaper/reader-host tauri build --features test-port --bundles app`. CI runs `reader`, `pages`, `selection`, `annotations` and `macos` there; suites that use more of the DevTools protocol (touch, window sizes, printing to PDF) run on Windows.

On Linux the same build (`--features test-port --no-bundle`) runs `reader`, `pages`, `selection`, `annotations`, `library` and `notes` with real mouse and key input. Needed: `xdotool`, `imagemagick`, and without a desktop `xvfb` with a window manager (`openbox`) and a session bus: `dbus-run-session -- node e2e/reader.mjs …`. Without a session bus GTK waits 30 s before the window opens.

Each prints a JSON report and exits non-zero on a failed check; screenshots go to the out folder.

## Environment notes (this PC)

- Windows 11, 16 GB RAM, 4 GB GPU — the machine budgets are measured on. A GPU is optional for users (Plan: minimum hardware is 16 GB RAM, GPU optional); without one, local models run on the processor, slower.
- Repository path contains a space (`D:\local LLM\…`). If a native build tool fails because of it, record it and use a short path.
- Native libraries (PDFium, ONNX Runtime, llama.cpp) are fetched prebuilt with `cargo xtask fetch-natives`, never compiled here.
- Page models are fetched with `cargo xtask fetch-models` into `.natives/models` (the OCR models, which ship with the app; `--all` adds the layout model). Every file is pinned by SHA-256.

## Try a package on a clean system

The computer that built a package has everything the package may have forgotten. After `bundle`:

```
cargo xtask package-check <folder the app is installed in>    # Windows
docker run --rm -v "$PWD:/w:ro" ubuntu:24.04 bash /w/.github/scripts/check-deb.sh /w/target/release/bundle/deb/<file>.deb /w/fixtures/documents/product-manual.pdf
```

`check-appimage.sh` does the same for the AppImage. On a Mac:

```
bash .github/scripts/check-dmg.sh target/release/bundle/dmg/<file>.dmg fixtures/documents/product-manual.pdf
```

CI runs them all.

## Known pitfalls

- **`gen` is a reserved word in Rust 2024**; name functions `generate`.
- **Crates that compile C code break the local Linux/macOS checks.** From Windows, `cargo check --target x86_64-unknown-linux-gnu` fails as soon as any dependency's build script needs a C compiler for that target (seen with `ring`, pulled in by `rustls` through `ureq`; `xtask` now downloads with the system `curl` instead). Contract and core crates must never depend on such crates. Adapters may; from the first adapter on, the local cross-check runs on contract and core crates only, and the CI jobs on native Linux and macOS runners check everything.
