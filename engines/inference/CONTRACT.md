# Inference engine — contract

Version: 0.19.0     Stability: experimental      Tier: T1
Crates: `ep-inference-contract` (types), `ep-inference-core` (ports, request building, Replay), `ep-inference-adapter-llamacpp` (sidecar), `ep-inference` (facade)

## Purpose
One interface to every language model, local or remote, with routing by policy and task and guaranteed structured output (Draft 2.2 §14.1, ADR-005). Phase 1 M5 first slice: the local llama.cpp sidecar and the Replay backend; remote adapters, embeddings and the separate `inference-host` process follow (P1.M5.INF.5–8).

## Commands
All experimental. Errors are `CommandError::Failed { kind }` with the kinds below.

| Command | Input → Output | Permission |
|---|---|---|
| `inference.complete` | `LlmRequest` → `LlmResponse` (streamed when `stream` is set) | read |
| `inference.models` | `null` → `Models { models: [ModelInfo], runtime: Runtime }` | read |
| `inference.search_models` | `null` → `Models` (searches the folders again) | read |
| `inference.add_folder` | `{ path }` → `Models` (the folder is searched at once, and from now on) | create |
| `inference.remove_folder` | `{ path }` → `Models` (nothing on disk is touched) | create |
| `inference.choose` | `{ order?, keep_ready?, use_gpu?, runs?, chat?, chat_model?, hidden?, routes?, paper_limit?, enhance? }` → `Models` (the order in which models are tried, `[]`: automatic again; whether one is kept ready; whether the graphics card is used — off: the processor only, and a running model is started again; the mode and its models: *Three modes*) | create |
| `inference.vision_read` | `VisionRead { pictures: [{ image: BlobRef, question, data? }], consent, background, stream? }` → `VisionAnswer { texts: [string], model, total_ms }` | create |
| `inference.at_once` | `{ task, sensitivity }` → `AtOnce { most, context, model }` (how many requests of this kind are worth sending at the same time, how many tokens the model that answers them reads, and which one that is now: what was made with another model can be told from what was made with this one) | read |
| `inference.status` | `null` → `Status` (with `place`: where the running model is — `all` on the graphics card, `part` of it, or `none`: the processor; `need` the memory it wanted) | read |
| `inference.load` | `{ model? }` → `Status` (starts the runtime with that model, or the first of the order that can be used; returns when it answers) | read |
| `inference.warm` | `null` → `Status` (makes a model ready when the user wants one kept; called when the app starts) | read |
| `inference.unload` | `null` → `Status` (stops the runtime, frees the GPU) | read |

`LlmRequest { task, messages: [Message { role: system | user | assistant, content }], data?, schema?, prefill?, sensitivity: local_only | any, limits: { max_tokens, temperature }, background, quick, stream?: { id } }`
- `background` answers (digests) on this computer wait for what a person asked. One that is being written gives way at once and is begun again afterwards. The same when the person sends its kind of work to another model, or puts another local model first: it is begun again there, also while the model still reads the question.
- **A server on another computer answers many at once** (2026-12-24): what goes there takes no turn and waits for nobody. Background requests are at most 60 at the same time (measured: 60 were answered as fast as 25; of 120 the last one waited 80 s). When the server says it is busy (429, 503, 529) the limit is halved, the refused request is asked again after a pause (up to 8 times), and the limit grows again as answers come. A background request that takes three times as long as the others of that model (at least 20 s) is taken for lost and asked once more; the second time it is given all its time (measured: 2 of 100 ended empty after more than a minute). A server on this computer shares its one graphics card and takes turns like the local model. `at_once { task, sensitivity }` → `AtOnce { most }`: 60, or 1 where answers take turns.
- `task` names the job (`explain.draft`, `explain.check`, …); routing and model profiles key on it.
- `data` is the source text (paper passages). It is always sent as a separate, labelled data section after the instructions, **never** concatenated into a system or user instruction.
- `prefill` is the start of the answer; the model continues it, and the response includes it. It is not streamed again.
- **Room for the answer** (0.13.0). A model that thinks before it writes spends its thinking from `max_tokens`. A model on a server therefore gets at least 2 000, whatever was asked; a model on this computer gets what was asked. An answer without a word (a `prefill` alone is none) is no answer: a server is asked once more, with twice the room when it was cut off; what stays empty fails with `empty_answer`.
- **What the model reads** (0.13.0): `AtOnce.context`, in tokens, for what it is given and what it writes. On a server it is what the server says in its list of models (kept in `checks[model].context` when the model is set up), else 32 000 on another computer and 8 192 for Ollama and on this computer. A caller shows no more than fits.
- `schema` (JSON Schema): the runtime is made to follow it (llama-server `json_schema`); the result is parsed and checked; on failure the call is retried once — with twice the room when it was cut off, else a little less rigid — then fails with `bad_output`. The answer starts with the JSON at once: a model cannot "think" first and use up its room (founder report, 2026-11-24).

`LlmResponse { content, model, route_reason, usage: { prompt_tokens, completion_tokens, first_token_ms, total_ms } }`

`Models { models: [ModelInfo], folders: [Folder], order: [id], own_order, keep_ready, memory?: { device, total, free }, runtime }`
`ModelInfo { id, name, file, path, size, licence, kind: chat | embedding | vision_part | other, architecture, quantisation?, state: ready | loaded, recommended, context, needs, problem? }`
`Folder { path, models, other_formats, missing, partial, own }` (`own`: added by the user, can be removed)

### Automatic model search (founder request, 2026-11-24)
- Every model folder is searched **with its sub-folders** (at most 8 deep, 60 000 entries, 8 s; hidden and system folders are skipped, folder links are not followed). The folders: the app's `models/llm`, the ones the user added, `EP_LLM_DIR` (development).
- Every GGUF file is recognised **from its header, not its name**: what it is for (writes answers, search vectors, the picture part of another model, something else), name, size, quantisation, licence, context. Broken files are ignored; later parts of a split model are not models. Files in other formats are counted, so the app can say why they are not offered.
- **Suggestion:** Qwen3-4B Q4_K_M, the model measured to answer right (ADR-005), with a graphics card and without; else the largest chat model that runs well on an ordinary computer (up to 3 GB); else the smallest.
- Choices are kept in a small file of the app; nothing is written into the model folders.

### One model, kept ready (founder request, 2026-11-24)
- **One model answers every kind of work** and stays loaded, so that no answer waits for a model. It is loaded a moment after the app starts (`keep_ready`, can be switched off).
- **Order:** the user's first choice, second choice, …; without one: the suggestion, then smaller models (three in all). Models that are gone are left out.
- **Memory first:** before loading, the free memory of the graphics card is measured (`--list-devices` of the same build, less what other programs use — Windows promises every program nearly the whole card) and compared with what each model needs (weights, cache counted from the header, working memory). The first that fits is used, with a shorter context if that is what is missing. When none fits whole, the smallest is shared with the processor. The memory of a model that was just ended comes free late: it is measured again for a few seconds before a smaller model is taken.
- **Next one** when a model does not start, or is slower than 3 tokens a second twice in a row. The reason is in `Status`, in the route reason and in `model.fallback`; the app says it once and offers the order.
- **Back to the first choice:** a background answer looks again after 10 minutes and changes back when the first choice fits in the place of the running one; a change of the order does so when nobody is waiting. A person's answer never waits for a change of model.

### Looking at pictures (P1.M5.INF.10, 2026-11-25)
- `vision_read` needs `consent: true` (else `consent_needed`); pictures stay on this computer (guarantee 4). At most 60 pictures, each at most 8 MB.
- The model is a chat model with its picture part (`mmproj-…`) found next to it; the smallest such pair. Without one: `no_vision_model`. `Models.vision?: { id, name }` says which.
- **One model at a time:** the vision model takes the place of the answering model. The free memory is measured first; the picture part stays on the card as long as it fits there (it is the slow one), then llama.cpp decides how much of the rest; only without room for it does it run on the processor.
- **A person's question goes first:** between pictures (and in the middle of one) the batch gives way, the answering model answers, the batch goes on. Other background work (digests) waits for the end of the batch, so the models do not change places for every picture. At the end the answering model is made ready again when the user wants one kept ready.
- The place of a picture in the paper's words (caption) is sent as data, never as instructions.
- Progress: `inference.vision { id, done, total, text }` after each picture (with `stream`); the text grows as `inference.token`.

### Embeddings (plan 2026-12-12 B1, 2026-12-13)
- `embed { texts: [String] (≤ 64), kind: query | passage }` → `Embedded { model, dims, vectors: [[f32]] }`: one unit vector per text, in order. `embedder` → `Embedder { model }?`: the model `embed` would use, nothing started.
- The model is an embedding GGUF in the model folders (header with pooling, or a BERT architecture); the smallest when there are several. Never a chat model, never offered as one. Without one: `no_embedding_model`.
- Each family gets the words it was trained with (`core/src/embed.rs`): e5 `query: ` / `passage: `, nomic `search_query: ` / `search_document: `, bge a sentence before a query. A text is cut to 1 500 characters, and one that is still longer than the 512 tokens the model reads (numbers, equations) to its first 512; it never costs the other texts of the call their vectors.
- **Its own server, beside the answering model:** a second `llama-server` with `--embeddings --pooling mean`, on the processor (`-ngl 0`: small and quick there, the card stays for the answering model), batches of 32, started on first use, stopped after 10 minutes unused. Same sidecar rules (loopback, own key, Job Object).
- Measured (e5-small-v2 Q8_0, 35 MB, 384 dimensions, this machine): first call with start 5 s.
- The model chosen for the app: `ggml-org/e5-small-v2-Q8_0-GGUF` (MIT, published by the llama.cpp project; file `e5-small-v2-q8_0.gguf`, SHA-256 `afdfb5c342d2efc2a051c426dd1d00913495d5f2bbceaea100d2f3892aa31cbc`), English only. A multilingual model (Persian) is left for later: no conversion of `multilingual-e5-small` by its authors or by the llama.cpp project exists (2026-12-13).

`Runtime { backend: cuda | vulkan | cpu | none, build }` — the llama.cpp build that will run (ADR-005: Vulkan by default, CUDA when present, CPU always; the Vulkan package also holds the CPU code, so it serves machines without a Vulkan driver, with no layers on the GPU).

`Status { state: stopped | starting | ready | failed, model?, backend?, error?, wanted?, fallback?, ready_ms? }`

Error kinds: `no_model` (no model file found), `no_runtime` (no llama.cpp build found), `start_failed`, `runtime_failed` (the sidecar stopped answering; it is restarted on the next call), `server_busy` (a server has too much to do, also after it was asked again), `not_offered` (a model that is not among those of the chat), `bad_output` (schema not met after one retry), `empty_answer` (the model wrote nothing, also when asked again), `remote_not_allowed` (local-only data and no local backend), `consent_needed`, `no_vision_model`, `no_embedding_model`, `too_many_texts`, `cancelled`; for servers at home `other_network`, `overlay_network`, `key_moves`.

## Servers and where models run (plan C3)

| Command | Input → Output | Permission |
|---|---|---|
| `inference.add_server` | `AddServer { kind: openai \| anthropic \| ollama, name, address, key?, trusted, overlay }` → `Server` | create |
| `inference.look_for_servers` | `LookForServers { address, ports, trusted, overlay }` → `{ ports: [PortSeen { port, address, kind, program?, state: open \| key \| other \| nothing, models, error? }] }` (one computer at home; the usual ports when none is given, at most 10; no key is sent) | read · network |
| `inference.change_server` | `ChangeServer { id, name?, address?, key?, key_goes_too, trusted, overlay }` → `Server` (another name, address, port or key; `key: ""` takes it away; models and routes stay). A new key is tried first; one that is refused changes nothing | create |
| `inference.remove_server` | `{ id }` → `null` (its key is deleted from the key store) | create |
| `inference.server_models` | `{ id }` → `{ models: [String] }` (asked from the server: `/v1/models`, Ollama `/api/tags`) | read · network |
| `inference.check_server_model` | `{ id, model }` → `Server` (one short question, when the model is set up: `checks[model]`) | read · network |
| `inference.set_server_models` | `{ id, models }` → `Server` (the models offered beside the local ones) | create |
| `inference.paper_use` | `{ papers }` → `[PaperUse { paper, tokens, about, limit }]`: what services used for these papers | read |
| `inference.paper_go_on` | `{ id?, yes }` → `null`: the person's answer to `inference.paper_limit`; without an id the window says that it is there and can ask | create |

- `Server { id, kind, name, address, on_this_computer, at_home, models, checks, has_key, key_until_closed }`. One adapter, `ep-inference-remote`, speaks OpenAI's `/v1/chat/completions` (OpenAI, vLLM, LM Studio, university servers; Ollama through its OpenAI-compatible `/v1`) and Anthropic's `/v1/messages`, both streamed. A server at `localhost` or a loopback address (127.0.0.0/8, `::1`) runs on this computer; an address is judged as an IP address, never by how its text begins. A busy server (429, 502, 503, 504, 529) is asked twice more, after 1 and 4 seconds.
- **Checking a model** (0.11.0). When a model is set up it is asked one fixed question with every setting the app uses. A setting it says it does not take (`temperature`, `response_format`, `stream_options`; `max_tokens` is then sent as `max_completion_tokens`) is left out and it is asked again. `checks[model] { ok, leaves_out, error?, ms, context?, worked, at, again_at? }` is kept with the server; requests send only what was found and try nothing out. A model that failed is not chosen by itself, and Settings shows why. *Test again* repeats the check.
- **Keys** are typed by the person and kept in the operating system's key store (Windows Credential Manager; on Linux the desktop's keyring, through the Secret Service) under `server:<id>`; never in files, settings, events, logs or exports. `has_key` only says one is there. A Linux system without a keyring holds the key in memory until the app closes: `key_until_closed` is then true and Settings says so (0.9.0). Test hook: `EP_KEYSTORE=memory` makes the Reader keep keys in memory.
- **Servers at home** (0.18.0, ADR-021). Plain `http://` is for this computer and the home network; for the internet it is refused, after a redirect too. Home is 10/8, 172.16/12, 192.168/16, 169.254/16, fc00::/7, fe80::/10, and a name (`.local`, `.lan`, `.home.arpa`, one word) while it leads there: the address that was checked is the one connected to. 100.64.0.0/10 needs `overlay`, a yes of its own.
  - `trusted` is the person's yes to the network the computer is in; without it nothing is asked (`other_network`). The engine keeps a mark of that network (the hardware address of the next hop) and compares it on every connection before anything is sent. In another network the request fails with `other_network`. Where the system names no next hop, the yes holds until the app closes.
  - The key goes only to the scheme, host and port it was given for. `change_server` to another place fails with `key_moves` unless `key_goes_too` or a new key is given.
  - A server at home is **not this computer**: `local_only` text never goes there, and its requests are in the network log. It answers one question at a time, has five minutes to load a model, and its tokens are not counted.
  - The bus keeps the field `key` of `add_server` and `change_server` out of its log.
- Pictures go to a server for one kind of work only, `equations` (guarantee 6).
- `route.decided` carries `server: true` when a server answered (status line *Answered by …*).
- **Equations by itself** — `Models.equations?: { model, server, here, fit?, keeps_meaning, enhance? }` is the model that corrects equations now. `choose { enhance }` says whether it may do so by itself, behind the connections (ADR-020); the answer is for this model only, and another one is asked about again. When its check is kept, `inference.models_changed` is sent.
- **Three modes** (0.19.0) — `inference.choose { runs, chat, routes }`, shown in `Models { runs, chat, routes, now, servers }`:
  - `local` (default): models on this computer and on servers at home (Ollama, LM Studio, a home server). Nothing goes to a service elsewhere, also when a route names one.
  - `api`: services elsewhere only. Without one there is no model: the local model does not take its place.
  - `hybrid`: all of them.
  - **Each mode keeps its own choices.** `chat` and `routes` are those of the chosen mode; `choose` with `runs` changes the mode first, then writes `chat` and `routes` there.
  - `chat`: the models offered in the chat, in the order of the window; `[]`: none, and the chat is refused. `now.chat` is the one new chats begin with: the one chosen last (`choose.chat_model`, kept for each mode), else the first of `chat`. `ChatRequest.model` (Knowledge) names one of them for a chat; any other is refused with `not_offered`. An answer ends with the model it began with. Every other kind of work has one model, in `routes`.
  - `hidden`: models on this computer the person took off the list; their files stay.
  - **What is wrong with a model** is kept in `checks`, from tests and from real answers: `error` of the last failure, `again_at` only when the service said when. An answer clears it. `inference.models_changed` tells the window.
  - A model is written `local` (the first of the order that can be used), `local/<model id>` (this one), `<server id>/<model>`, or `off` (the person switched this work off).
  - `now` says where each kind of work goes, after the rules below. A kind that is missing has no model. A window shows this and decides nothing itself.
  - Where nothing is chosen: `local` uses the model on this computer, else the first server at home; `api` the first service; `hybrid` sends `chat` and `reading` to the first server and keeps the rest here.
  - A chosen model that is gone, that does not belong to the mode, or that does not answer is **never replaced by another one**: the request fails and says so. Only `local` follows the order.
  - `remove_server` and `set_server_models` take the models that are gone out of every mode.
  - A file of 0.3.0 had one table for all modes. It is read once and kept as `modes`: every kind of work goes to the model it had. *Everything on one service* becomes `local` when that service was at home.
  - **Kinds of work** (route keys), from the first part of the task name: `chat` (`chat.*`, `tool.*`), `explain` (`explain.*`), `digest` (`digest.*`, `find.*`, `judge.*`, `connections`), `links` (`links.*`, `refs.*`), `notes` (`notes.*`), `sorting` (`sort.*`), `reading` (`outline.*`, `quick_read`, `matrix.*`, `methods.*`, `table.*`), `translate` (`translate.*`), `equations` (below).
  - *Add a server by hand* can name models and, for each, the kinds of work it does: the app adds the server, offers those models (`set_server_models`) and sets their routes (`choose`) in the mode they belong to. A model name need not be listed by the server (OpenRouter and others list hundreds).
  - The kind of a request is the first part of its task (`chat.answer` → `chat`; `find` and `judges` count as `digest`).
  - **`equations`: pictures on a server.** Correcting a formula shows the model the picture of that formula (Document `document.correct_equation`). This work has no default: it goes nowhere until a route names a server's model, also in `api` (the app writes that route when a new service is connected for everything, ADR-020), and it is no reason to keep the local model loaded. No command sends a picture: the host joins the Document engine to `Inference::see` in code. The model is asked to think little (`reasoning_effort: low`, left out where refused) and with its own temperature. `route.decided` carries `pictures: n`.
  - A request marked `local_only` never goes to a server off this computer, whatever the switch says: it runs on the local model (or a server on this computer). Callers mark it so for an air-gapped paper (Knowledge `sensitivity`).

### A limit for each paper (ADR-020)
- `LlmRequest.papers` names the papers a request reads. The client fills it in from the same answer that says how far the text may go (`Reach`), so a caller cannot give one without the other. Every answer of a server that is neither on this computer nor at home is counted for them, also one that is asked again, in equal parts: `prompt_tokens + completion_tokens` as the service says. When it says nothing, they are estimated (4 letters a token, 1,000 tokens a picture) and `about` is true.
- The limit is `Choices.paper_limit` (`inference.choose { paper_limit }`): 100,000 unless chosen, 0 for none. The counts are kept in `llm-usage.json` beside the choices.
- **At the limit** a request with `background` fails with `paper_limit`; it asks nobody. For any other request the engine publishes `inference.paper_limit` before it sends anything and waits for `inference.paper_go_on`. Calls about the same papers share one question. A yes lets the papers use as much again; it does not wake work in the background. A no, no answer in 10 minutes, or no window (command line, MCP) fails with `paper_limit`.
- A call that has begun is never stopped by the limit: the answer is remembered for its correlation id. So one call can go beyond the limit, by what it uses itself.
- Not counted for any paper: requests that name none, such as a question to the whole library.

### Is a model good enough for equations? (ADR-020)
- `checks[model].equations { version, fit: suitable | mistakes | slow, right, of, ms, keeps_meaning }` is what Document `try_equation_model` found. `fit` is the strict verdict: whether it may work through a whole list. `keeps_meaning` is the second one: good enough for the connections. `Inference::may_enhance` says whether work may go to it by itself (`keeps_meaning` and the person's yes). The result of an older version of the check is not shown and counts as none.

## Events (hub)
- `inference.paper_used` `PaperUse` — a service used tokens for a paper. `inference.paper_limit` `{ id, papers, limit }` — these papers reached their limit and work waits for a yes.
- `inference.token` `{ id, text }` — the next piece of a streamed answer (`stream.id` of the request). The final `LlmResponse` is the exact text.
- `model.loading` `{ model }`, `model.loaded` `{ model, backend, ms }`, `model.unloaded` `{ model }`.
- `model.fallback` `{ wanted, used, reason: not_enough_memory | start_failed | too_slow }` — another model than the first choice is used.
- `route.decided` `{ task, backend, model, reason }`.
- `inference.vision` `{ id, done, total, text }` — a picture was read.
- `network.request` `{ purpose: model | download, name, url, status, ms }` — a request left this computer, or tried to (`status` 0: no answer). `name` is the host; `url` has no query, user or password. Requests to a server on this computer are not reported. The host reports its downloads with `ep_inference::report_request`; Knowledge keeps the log.
- `inference.status_changed` `Status` — the state of the runtime is another one (it starts, is ready, failed, was stopped). Who shows the state asks `inference.status` once and follows this event; nobody asks by timer.
- `inference.models_changed` `{}` — folders, choices or models changed.

## Ports
- `InferenceBackend` (core): `caps()`, `complete(request, on_token, cancel) -> Completion`.
- Adapters: `LlamaCppSidecar` (T1), `Replay` (tests: recorded replies keyed by task and request hash; unknown requests fail loudly).

## Sidecar rules (ADR-005, guideline "the sidecar is hostile-until-proven")
1. `llama-server` is started from the pinned build in `.natives/llama-cpp-*` (or next to the app), **bound to 127.0.0.1 on a free port**, with a per-launch random API key.
2. Ready when `/health` answers; at most 60 s; one background warm-up request after the first load of a model (Vulkan's one-time pause).
3. It is a child of the app and stopped with it (Job Object on Windows); if it stops answering, the next call restarts it once, then fails with `runtime_failed`. One that was stopped on purpose (another model took its place, or it was unloaded) stays stopped: a late question, such as the warm-up, fails and does not start it.
4. Its output is parsed defensively: unknown fields ignored, broken lines skipped, a size limit per answer.
5. One model at a time (4 GB GPUs). Loading another model replaces the running one.
6. Started with an 8-bit cache (half the memory; without it when a model cannot), at most 512 MB for texts read before, on the real graphics card when there are two.
7. A server that writes nothing for 150 s is stuck: it is ended and started again once.

## Guarantees
1. With a schema, the output is valid JSON matching it, or the call fails with `bad_output` after one retry.
2. `data` is placed in its own section, labelled as data, after the instructions; it is never part of an instruction.
3. The route reason is returned with every answer and published as `route.decided`.
4. `local_only` requests never go to a backend off this computer: they run on the local model even when `runs` is `api` or `hybrid` (tested with a recorded server that fails the test if asked).
5. Cancelling a call stops the generation (the HTTP stream is closed; llama-server stops the slot).
6. A picture is read only with consent, and only by a model on this computer. The one exception is the picture of a formula, for the server the person chose for `equations`; never of a paper that is kept offline.

## Budget (ADR-005, spike S3)
- Small model ready < 5 s (S3: 1.4–3.3 s); first token (warm) < 500 ms on GPU (S3: 100–340 ms).

## Quality
- Conformance through the bus with the Replay backend (`engines/inference/facade/tests/conformance.rs`): streaming, prefill, schema retry and failure, cancel, local-only refusal, data section.
- A live test with the real sidecar runs when a llama.cpp build and a model are found (skipped otherwise).

## Changelog
- 0.19.0 (2026-12-29): each mode keeps its own choices. `Choose.chat`, `Models.chat` (several models in the chat), `Choose.chat_model` (the one chosen last), `hidden`, faults of real answers in `checks`, error kind `not_offered`, `Models.now` (where each kind of work goes), `off` and `local/<model id>` as routes. `runs: local` includes servers at home; `runs: api` leaves them out. A chosen model is never replaced by another one.
- 0.18.0 (2026-12-27): servers on the home network: `look_for_servers`, `change_server`, `AddServer.trusted`/`overlay`, `Server.at_home`, error kinds `other_network`, `overlay_network`, `key_moves`. A name such as `127.example.com` no longer passes for this computer. Keys are no longer written to the event log.
- 0.17.0 (2026-12-27): `LlmRequest.papers`, `paper_use`, `paper_go_on`, `paper_limit` and their events: tokens of services are counted for each paper and have a limit. `ModelCheck.equations`: whether a model is good enough for equations. `Inference::see` takes `Whose` (how far, whose, by itself or not).
- 0.16.0 (2026-12-27): the kind of work `equations`: pictures of formulas for a server's model the person chose; it has no default. Guarantee 6 names this exception.
- 0.15.0 (2026-12-25): `LlmRequest.quick`: a short answer wanted at once. A server model that thinks first is asked not to (`reasoning_effort: none`); a server that refuses the setting is asked without it. Measured with `gpt-5.6-luna`: a table explanation begins after 1–1.6 s in place of 3–7 s.
- 0.14.0 (2026-12-25): event `inference.status_changed` with the new `Status`.
- 0.13.0 (2026-12-25): every answer of a server model has room for thinking; an empty answer is asked for once more and then fails with `empty_answer`; `AtOnce.context` and `ModelCheck.context`: how much the model reads; `AtOnce.model`: which model would answer.
- 0.12.0 (2026-12-24): background requests go to a server on another computer many at the same time, with a limit that adapts; `at_once`; error kind `server_busy`.
- 0.11.1 (2026-12-24): background work begun on one model goes on where the person now sends it, at once; the local model leaves the memory when no kind of work goes to it. `connections` and `tool.*` follow the rows `digest` and `chat`; before, they had none and stayed local in `hybrid`.
- 0.11.0 (2026-12-23): `check_server_model` and `Server.checks`: a model of a server is checked once, when it is set up; settings it does not take are not sent to it. A busy server is asked again.
- 0.10.0 (2026-12-22): event `network.request`: requests to models on other computers, and downloads of the host, are in the network log.
- 0.10.1 (2026-12-22): the suggestion is the same with and without a graphics card (before: LFM2.5-1.2B without one), and smaller models follow by size alone.
- 0.10.2 (2026-12-22): a model that was stopped on purpose is not started again by a late question.
- 0.10.3 (2026-12-23): `embed`: a text of more tokens than the model reads is cut to what it reads; before, the whole call failed (`runtime_failed`).
- 0.8.0 (2026-12-13): servers (`add_server`, `remove_server`, `server_models`, `set_server_models`), `choose.runs` and `choose.routes`, `Models.{servers, runs, routes}`; `route.decided` says `remote`; keys in the key store (C3).
- 0.7.0 (2026-12-13): `embed` and `embedder` (embedding model on its own server, on the processor).
- 0.6.0 (2026-12-11): `choose.use_gpu` and `Models.use_gpu` (graphics card on or off); `Status.place` and `Status.need`. Layers are forced onto the card only when the whole model fits the free memory measured; otherwise llama.cpp fits what it can.
- 0.5.0 (2026-11-25): `vision_read`; `Models.vision`.
- 0.4.0 (2026-11-24): one model in the user's order instead of one per task (`choose` replaces `assign`); memory measured before loading, next model when it does not fit, start or keep up; kept ready from the start of the app; background answers give way; schema answers never "think" first.
- 0.3.0 (2026-11-24): `LlmRequest.background` (people go first); tasks `digest` and `find`.
- 0.2.0 (2026-11-24): automatic model search, suggestion, a model per task; `search_models`, `add_folder`, `remove_folder`, `assign`.
- 0.1.0 (2026-11-21): first slice (P1.M5.INF.1–4, INF.6 local routing).
