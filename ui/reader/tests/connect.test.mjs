// Connecting a service: the refusals in plain words, the model to start with, what answers now, and
// a text for every step that is shown.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { HELP, HERE, PROVIDERS, SERVICES, WAYS, answersNow, canStillType, keyPage, kindOf, modelToStart, modelsShown, nameOf, whyNot } from "../src/shell/connect.ts";

test("a_refusal_is_said_in_plain_words", () => {
  const cases = {
    "HTTP 401: Incorrect API key provided": "key",
    "HTTP 403: forbidden": "key",
    "HTTP 429: You exceeded your current quota, please check your plan and billing details": "credit",
    "HTTP 400: Your credit balance is too low to access the API": "credit",
    "HTTP 402: Insufficient funds": "credit",
    "HTTP 429: Rate limit reached": "busy",
    "HTTP 529: Overloaded": "busy",
    "this is not a server address": "address",
    "a server on another computer is reached with https://": "address",
    "HTTP 404: The model `x` does not exist": "missing",
    "not a list of models: expected value": "missing",
    "the server did not answer in time": "reach",
    "client error (Connect)": "reach",
    "this is another network than the one trusted for this server, so nothing was sent": "network",
    "a server at home is asked only in a network the person trusts": "home",
    "this address belongs to an overlay network such as Tailscale": "overlay",
    "the name nas.lan does not lead to a computer on the home network (dns)": "name",
    "a server on the internet is reached with https://": "address",
    "connection refused: no program answers at 192.168.1.20:8080": "reach",
    "HTTP 400: unsupported parameter": "other",
    "": "other",
  };
  for (const [error, reason] of Object.entries(cases)) assert.equal(whyNot(error), reason, error);
  assert.ok(canStillType(whyNot("HTTP 404: no such path")), "a service without a list of models can still be used");
  assert.ok(!canStillType(whyNot("HTTP 401: invalid key")));
});

test("models_that_answer_come_first_and_one_is_offered", () => {
  const list = ["text-embedding-3-small", "gpt-4.1", "whisper-1", "gpt-5"];
  assert.deepEqual(modelsShown(list, ""), ["gpt-4.1", "gpt-5", "text-embedding-3-small", "whisper-1"]);
  assert.deepEqual(modelsShown(list, " GPT-5 "), ["gpt-5"]);
  assert.equal(modelToStart("openai", list), "gpt-5");
  assert.equal(modelToStart("anthropic", ["claude-opus-9", "claude-sonnet-9"]), "claude-sonnet-9");
  assert.equal(modelToStart("ollama", ["nomic-embed-text", "llama3:8b", "qwen3:4b"]), "llama3:8b");
  assert.equal(modelToStart("other", ["a", "b"]), "", "with several unknown models the person chooses");
  assert.equal(modelToStart("other", ["only"]), "only");
});

test("a_server_is_named_by_itself", () => {
  assert.equal(SERVICES.other.address, "", "the example is a hint, never a value");
  assert.equal(nameOf("openai", "https://api.example.com/v1"), "OpenAI");
  assert.equal(nameOf("other", "https://llm.example.org/v1"), "llm.example.org");
  assert.equal(kindOf("other"), "openai");
  assert.equal(kindOf("anthropic"), "anthropic");
  for (const s of ["openrouter", "gemini", "deepseek", "groq", "mistral", "lmstudio", "home"]) assert.equal(kindOf(s), "openai", s);
});

test("the_person_writes_a_link_only_for_other", () => {
  assert.equal(PROVIDERS[0], "other", "it stands first");
  assert.equal(keyPage(null), null);
  for (const s of PROVIDERS.slice(1)) {
    assert.match(SERVICES[s].address, /^https:\/\//, s);
    assert.match(keyPage(s) ?? "", /^https:\/\//, s);
    assert.ok(SERVICES[s].name, s);
    assert.equal(modelToStart(s, ["a", "b"]), "", `${s}: no model is chosen by accident`);
  }
  for (const s of ["other", "home", ...HERE]) assert.equal(keyPage(s), null, s);
  for (const s of HERE) assert.match(SERVICES[s].address, /^http:\/\/localhost:/, s);
});

test("settings_say_what_answers_now", () => {
  const local = { id: "m", kind: "chat", name: "Local 4B" };
  const server = { id: "s", name: "OpenAI", models: ["gpt-5"], checks: { "gpt-5": { ok: true } } };
  const all = (x) => ({ models: [], servers: [], runs: "local", routes: {}, order: [], runtime: { backend: "cpu" }, ...x });
  assert.deepEqual(answersNow(null), { is: "loading" });
  assert.deepEqual(answersNow(all({})), { is: "none" });
  assert.deepEqual(answersNow(all({ models: [local] })), { is: "here", model: "Local 4B" });
  assert.deepEqual(answersNow(all({ models: [local], runtime: { backend: "none" } })), { is: "none" });
  assert.deepEqual(answersNow(all({ servers: [server] })), { is: "none" }, "connected, but everything is kept on this computer");
  assert.equal(answersNow(all({ servers: [server], runs: "api" })).model, "gpt-5");
  const bad = { ...server, checks: { "gpt-5": { ok: false, error: "HTTP 401" } } };
  const now = answersNow(all({ servers: [bad], runs: "api", routes: { chat: "s/gpt-5" } }));
  assert.equal(now.ok, false);
  assert.equal(now.error, "HTTP 401");
});

test("every_step_of_every_service_has_its_text", () => {
  const texts = new Set([...readFileSync(new URL("../../kit/src/i18n.ts", import.meta.url), "utf8").matchAll(/^ {2}"([\w.]+)":/gm)].map((m) => m[1]));
  for (const w of WAYS) for (const x of ["way", "about"]) assert.ok(texts.has(`connect.${x}.${w.id}`), `${x} ${w.id}`);
  for (const s of HERE) assert.ok(texts.has(`connect.ready.${s}`), s);
  for (const s of [...PROVIDERS, ...HERE, "home"]) {
    assert.ok(HELP.some((h) => h.id === s), `${s}: no help`);
  }
  for (const h of HELP) {
    for (let n = 1; n <= h.steps; n++) assert.ok(texts.has(`connect.steps.${h.text}.${n}`), `${h.id} ${n}`);
    assert.ok(!texts.has(`connect.steps.${h.text}.${h.steps + 1}`), `${h.id}: a step that is not shown`);
    assert.ok(!h.page || h.page.startsWith("https://"), h.id);
  }
  for (const r of ["key", "credit", "busy", "address", "missing", "reach", "network", "home", "overlay", "name", "other"]) assert.ok(texts.has(`connect.why.${r}`), r);
});

test("no_way_into_settings_forgets_the_page", () => {
  for (const f of ["shell/NoModel.tsx", "assistant/ChatPanel.tsx", "assistant/understand.ts", "shell/AskView.tsx", "shell/LibraryView.tsx", "shell/SummarySheet.tsx", "intel/Peek.tsx"])
    assert.ok(!readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8").includes("setSettingsOpen("), f);
});

test("a_missing_model_is_shown_where_one_is_needed", () => {
  const read = (f) => readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8");
  for (const f of ["assistant/ChatPanel.tsx", "assistant/ExplainCard.tsx", "connections/MapView.tsx", "intel/AiOutline.tsx", "intel/TableView.tsx", "intel/TranslateCard.tsx", "shell/AskView.tsx", "shell/MatrixSheet.tsx", "shell/SortSheet.tsx", "shell/SummarySheet.tsx"])
    assert.ok(read(f).includes("<NoModel"), f);
  for (const f of ["connections/ConnectedPanel.tsx", "notes/continue.ts", "shell/LibraryView.tsx"]) assert.ok(read(f).includes("sayNoModel("), f);
  // Not while the list of models is still read: the card would flash at every start.
  assert.match(read("assistant/explain.ts"), /aiMissing = .*models\(\) !== null && !canExplain\(kind\)/);
});
