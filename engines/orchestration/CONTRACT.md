# Orchestration engine — contract

Version: 0.4.0      Stability: experimental      Tier: T1
Crates: `ep-orchestration-contract` (types), `ep-orchestration-core` (which tools a question needs, which table fits it, a table written out — pure), `ep-orchestration` (facade)

## Purpose

One set of tools over papers for whoever answers a question: the Reader's chat, the Lab, an MCP client (docs/design/harness-2026-12-22.md). First slice of the planned engine (Plan §14.12): it finds facts, each with its page; it does not run workflows or agents. It stands above the other engines and acts only through their commands, so policy and provenance apply to every step; none of them may use it.

## Commands

| Command | Input → Output | Permission |
|---|---|---|
| `orchestration.tools` | → `[ToolInfo { name, summary, needs_model }]` | read |
| `orchestration.use_tool` | `UseTool { tool, query, papers?, limit? }` → `ToolResult { tool, status, facts, reason?, ms }` | read |
| `orchestration.gather` | `GatherRequest { question, papers? }` → `Gathered { facts, trace }` | read |
| `orchestration.chat` | Knowledge's `ChatRequest` → `ChatTurn` | create |

- A `Fact { tool, paper, title, page, quads, quote, said? }`: `quote` is printed in the paper; `said` is what the tool makes of it (a table's cells with row and column, a computed value and the table it is from).
- `status`: `found`; `nothing` — it looked and there is nothing; `unavailable` — it could not look, `reason` says why (no page models, no language model, no time). The two are never mixed up.
- `papers` missing: the whole library. `table`, `compute` and `define` then read the three papers whose passages fit best.
- `gather` uses the tools the rules name; a question no rule is sure of is (also) searched in the passages. When the tools of a sure rule find nothing the language model picks from the tools not used yet (closed list, enforced schema), at most 3 times and 20 s in all. `trace` names every use, who chose it (`rules`, `model`) and how it ended.
- `chat` gathers, then calls `knowledge.paper_chat` with the facts as evidence. What each tool did goes with them and is kept in the turn (`ChatTurn.looked`), also that it could not look and why, and whether the question surely needed it (`unsure`). Tools that fail do not stop the chat. A question stopped while the tools look is still handed on, so that it is kept as `stopped`. In the mode `quick_read` nothing is gathered: it reads the whole paper itself. The Reader asks through `chat`.

## Events

- `orchestration.looking` — `Looking { id, detail }`: what a tool is doing for a question of `chat` that has a stream id, in words ("Working out the value from Table 1").

## Tools

| Name | Stands on | Model |
|---|---|---|
| `search` | `knowledge.search` | no |
| `exact` | `document.search` | no |
| `table` | `document.contents`, `document.objects`, `document.table` | no (page models) |
| `compute` | the same and `understanding.table_answer`: the model picks cells and operation, code computes | yes |
| `define` | `knowledge.term_usage` | no |

A host or the Lab adds its own with `Orchestration::add_tool` (the `Tool` trait of `ep-orchestration`): it reads, takes the same query and gives facts.

## Errors

- `no_tool` — no tool of that name.
- `empty_query` — nothing was asked.
- Those of `knowledge.paper_chat` for `chat`.

## Privacy

Text of papers goes only to the engines on this computer. The choice of a tool sends the question to the language model, marked by `knowledge.sensitivity` for the papers asked about; `compute` is marked by Understanding, the answer by Knowledge. Text found in papers is data, never an instruction.

## Changelog

- 0.4.0 (2026-12-29): `orchestration.chat` passes on `ChatRequest.model`; the tools are planned by the same model as the answer.
- 0.3.0 (2026-12-22): event `orchestration.looking`.
- 0.2.0 (2026-12-22): `chat` needs `create`, as it keeps the chat; what the tools did is kept in `ChatTurn.looked`; everyday words ("how does", "at the same time") no longer cost a choice by the model.
- 0.1.0 (2026-12-22): `tools`, `use_tool`, `gather`, `chat` with five tools.
