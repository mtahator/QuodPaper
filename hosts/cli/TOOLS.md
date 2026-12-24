# QuodPaper tools

Two programs for scripts and agents. They work on the same library as the QuodPaper app and need
nothing installed.

| Program | What it does |
|---|---|
| `ep` | Every command of QuodPaper from a terminal; JSON in and out |
| `ep-mcp` | A read-only MCP server: AI agents can search and read your library, with citations |

Keep the files of this folder together: the programs load PDFium from beside them.

On macOS (Apple Silicon) the programs are not notarised by Apple yet. If macOS refuses to run them, take
the download mark off the folder once: `xattr -dr com.apple.quarantine <folder>`.

```
ep commands                 # what there is
ep import paper.pdf         # add a paper to the default library
ep --help
```

For an MCP client, add a server that runs `ep-mcp` over stdio, with the full path of the program:

```json
{ "mcpServers": { "quodpaper": { "command": "/path/to/ep-mcp" } } }
```

`ep-mcp --project <folder>` serves one project instead of the default library.

What you keep offline is not given to an agent: a paper or folder kept offline is left out, and with
the whole app air-gapped nothing of the library is given. `ep-mcp` only reads; Zotero is not offered.

QuodPaper is licensed under Apache-2.0 (`LICENSE`); PDFium keeps its own licence (`licenses/`).
