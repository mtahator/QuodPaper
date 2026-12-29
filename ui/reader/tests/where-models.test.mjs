import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { billingPage } from "../src/shell/connect.ts";
import { canAnswer, canSee, chatMenu, chatWith, connectedFor, EQUATIONS, equationModel, equationState, faulty, KINDS, limitOf, modeFor, modelsOf, oneForAll, plain, ROUTED, rowModels, servedNow, standing, tickKind, tokens, USES, whereTo, withChat, withWork, WORK_ICON, worksOf } from "../src/shell/where-models.ts";

const online = { id: "s1", kind: "openai", name: "University", address: "https://api.example.com", models: ["big", "small"], has_key: true };
const near = { id: "s2", kind: "ollama", name: "Ollama", address: "http://localhost:11434", models: ["tiny"], has_key: false, on_this_computer: true };
const home = { id: "s3", kind: "openai", name: "Home", address: "http://192.168.1.20:8080", models: ["mid"], has_key: false, at_home: true };
const servers = [online, near, home];
const nothing = { runtime: { backend: "none" }, models: [], order: [], servers: [], runs: "local", routes: {}, chat: [], now: {} };
const file = (id) => ({ id, name: `Model ${id}`, kind: "chat" });
const here = { ...nothing, runtime: { backend: "cpu" }, models: [file("a"), file("b"), { id: "e", name: "E", kind: "embedding" }], order: ["b"], chat: ["local"], now: Object.fromEntries(KINDS.map((k) => [k, "local"])) };
/** As the engine answers when every kind of work goes to one model. */
const allTo = (to, more = {}) => ({ ...nothing, servers, runs: "api", chat: [to], routes: Object.fromEntries(ROUTED.map((k) => [k, to])), now: Object.fromEntries(ROUTED.map((k) => [k, to])), ...more });

test("each mode has its own models", () => {
  const all = { ...here, servers };
  const to = (runs) => modelsOf(all, runs).map((m) => m.to);
  assert.deepEqual(to("api"), ["s1/big", "s1/small"]);
  assert.deepEqual(to("local"), ["local/b", "local/a", "s2/tiny", "s3/mid"], "nothing online");
  assert.deepEqual(to("hybrid"), ["s1/big", "s1/small", "local/b", "local/a", "s2/tiny", "s3/mid"], "in the order of the cards");
  assert.deepEqual(modelsOf({ ...all, hidden: ["b"] }, "local").map((m) => m.to), ["local/a", "s2/tiny", "s3/mid"], "one taken off the list");
  assert.deepEqual(modelsOf(null), []);
});

const names = (all) => chatMenu(all).map((m) => m.to);

test("the menu of the chat has the ticked models only, in the order of the cards", () => {
  const all = { ...here, runs: "hybrid", servers, chat: ["local", "s1/big"], now: { chat: "local" } };
  assert.deepEqual(names(all), ["s1/big", "local/b"]);
  assert.deepEqual(names({ ...all, runs: "local" }), ["local/b"], "one that is not of the mode");
  assert.deepEqual(names({ ...all, chat: ["local/gone"] }), []);
  assert.deepEqual(names({ ...all, chat: [] }), []);
  assert.deepEqual(withChat(all, "s2/tiny", true), ["s1/big", "local/b", "s2/tiny"]);
  assert.deepEqual(withChat(all, "local/b", false), ["s1/big"]);
});

test("a chat keeps its model while it is in the menu", () => {
  const all = { ...here, runs: "hybrid", servers, chat: ["s1/big", "s1/small", "local/a"], now: { chat: "s1/small" } };
  const at = (own, a = all) => { const c = chatWith(a, own); return [c.model?.to ?? null, c.moved]; };
  assert.deepEqual(at("local/a"), ["local/a", false]);
  assert.deepEqual(at(null), ["s1/small", false], "a new chat: the one chosen last");
  assert.deepEqual(at("s2/tiny"), ["s1/small", true], "its own was unticked");
  assert.deepEqual(at("s2/tiny", { ...all, now: { chat: "s9/gone" } }), ["s1/big", true], "the chosen one is gone too");
  assert.deepEqual(at("s1/big", { ...all, chat: [] }), [null, true]);
  assert.deepEqual(at("s1/big", null), [null, false], "nothing is known yet");
  // A fault does not move the choice.
  const bad = { ...online, checks: { small: { ok: false, error: "HTTP 401" } } };
  assert.deepEqual(at("s1/small", { ...all, servers: [bad] }), ["s1/small", false]);
});

test("the work a model does", () => {
  assert.deepEqual(worksOf({ ...here, chat: ["local"], now: { chat: "local", notes: "local/b", digest: "local/a" } }, "local/b"), ["chat", "notes"]);
});

test("one model for all in Local", () => {
  assert.equal(oneForAll(here), null, "it is so already");
  const mixed = { ...here, servers: [near], chat: ["s2/tiny", "local/a"], routes: { digest: "local/a", notes: "off" }, now: { ...here.now, chat: "s2/tiny", digest: "local/a", notes: "off" } };
  const { model, choice: one } = oneForAll(mixed);
  assert.equal(model.name, "tiny", "the one chosen last in the chat");
  assert.equal(one.chat_model, "s2/tiny");
  assert.deepEqual(one.chat, ["s2/tiny"]);
  assert.equal(one.routes.digest, "s2/tiny");
  assert.equal(one.routes.explain, "s2/tiny");
  assert.equal(one.routes.notes, "off", "what is off stays off");
  assert.equal(one.routes[EQUATIONS], undefined, "nobody chose a model for them");
  // A file on this computer does not check equations: the model they have stays.
  const eq = { ...mixed, chat: ["local/a"], routes: { equations: "s2/tiny" }, now: { ...mixed.now, chat: "local/a", equations: "s2/tiny" } };
  assert.equal(oneForAll(eq).choice.routes.equations, "s2/tiny");
  assert.equal(oneForAll({ ...eq, routes: { equations: "s2/tiny" }, now: { ...Object.fromEntries(KINDS.map((k) => [k, "local/a"])), equations: "s2/tiny" } }), null);
});

test("the state of a model comes from its last answer or failure", () => {
  const at = (error, more = {}) => standing({ ...online, checks: { big: { ok: false, error, at: 1, ...more } } }, "big", new Set(), 1000);
  const is = (s) => [s.state, s.run];
  assert.deepEqual(is(standing(online, "big")), ["untested", "off"]);
  assert.deepEqual(is(standing(online, "big", new Set(["s1/big"]))), ["testing", "loading"]);
  assert.deepEqual(is(standing({ ...online, checks: { big: { ok: true, at: 1 } } }, "big")), ["working", "ok"]);
  assert.deepEqual(is(at("HTTP 401: invalid key")), ["key", "failed"]);
  assert.deepEqual(is(at("HTTP 402: insufficient credits")), ["credit", "limit"]);
  assert.deepEqual(is(at("HTTP 429: too many requests")), ["busy", "limit"]);
  assert.deepEqual(is(at("could not connect")), ["silent", "failed"]);
  assert.deepEqual(is(at("something odd")), ["silent", "failed"]);
  assert.equal(at("HTTP 429", { again_at: 5000 }).again, 5000);
  assert.equal(at("HTTP 429", { again_at: 500 }).again, undefined, "that time is over");
  assert.ok(["HTTP 401", "HTTP 402", "HTTP 429", "x"].every((e) => faulty(at(e))));
  assert.equal(faulty(standing(online, "big")), false);
});

test("a fault of the key or the credit counts for all models of the service", () => {
  const of = (checks, model) => standing({ ...online, checks }, model).state;
  const bad = { ok: false, error: "HTTP 401", at: 5 };
  assert.equal(of({ big: bad }, "small"), "key");
  assert.equal(of({ big: bad, small: { ok: true, at: 1 } }, "small"), "key", "it worked before");
  assert.equal(of({ big: bad, small: { ok: true, at: 9 } }, "small"), "working");
  assert.equal(of({ big: bad, small: { ok: true, at: 9 } }, "big"), "untested", "the key is taken again");
  assert.equal(of({ big: { ok: false, error: "HTTP 429", at: 5 } }, "small"), "untested", "a limit is of one model");
});

test("a billing page is only that of a provider the app knows", () => {
  assert.match(billingPage("https://openrouter.ai/api/v1"), /^https:\/\/openrouter\.ai\//);
  assert.equal(billingPage("https://openrouter.ai.example.com/v1"), null);
  assert.equal(billingPage("http://192.168.1.20:8080"), null);
});

test("work goes where the engine says", () => {
  assert.equal(servedNow("chat", null), null);
  assert.equal(servedNow("chat", here), null);
  assert.equal(servedNow("chat", allTo("s1/big")).model, "big");
  // A model's name may hold a slash.
  const s = [{ ...online, models: ["lab/big"] }];
  assert.equal(servedNow("chat", allTo("s1/lab/big", { servers: s })).model, "lab/big");
  assert.equal(whereTo("notes", nothing), null);
  assert.equal(plain("local", here), "local/b");
  assert.equal(plain("local", nothing), null);
  assert.equal(plain("off", here), "off");
});

test("a model picked for one kind of work moves that work alone", () => {
  assert.deepEqual(withWork({ ...here, routes: { notes: "local/a" } }, "digest", "s2/tiny"), { notes: "local/a", digest: "s2/tiny" });
});

test("the models named when a server is added", () => {
  const rows = [
    { model: " moonshotai/kimi-k2 ", kinds: ["reading", "chat"] },
    { model: "anthropic/claude-opus-5.5", kinds: ["explain"] },
    { model: "", kinds: ["notes"] },
    { model: "moonshotai/kimi-k2", kinds: [] },
  ];
  assert.deepEqual(rowModels(rows), ["moonshotai/kimi-k2", "anthropic/claude-opus-5.5"]);
});

test("a kind of work ticked in one row leaves the others", () => {
  const rows = [
    { model: "a", kinds: ["chat"] },
    { model: "b", kinds: [] },
  ];
  assert.deepEqual(tickKind(rows, 1, "chat", true), [
    { model: "a", kinds: [] },
    { model: "b", kinds: ["chat"] },
  ]);
  assert.deepEqual(tickKind(rows, 0, "chat", false), [
    { model: "a", kinds: [] },
    { model: "b", kinds: [] },
  ]);
});

test("a kind of work is answered by its own model only", () => {
  assert.equal(canAnswer("reading", null), false);
  assert.ok(KINDS.every((k) => canAnswer(k, here)));
  // A model without a program to run it, a program without a model, a model of another kind.
  assert.equal(canAnswer("chat", { ...here, runtime: { backend: "none" } }), false);
  assert.equal(canAnswer("chat", { ...here, models: [] }), false);
  assert.equal(canAnswer("chat", { ...here, models: [{ id: "e", kind: "embedding" }], order: [] }), false);
  assert.ok(KINDS.every((k) => canAnswer(k, allTo("s1/big"))));
  // API without a service: the model on this computer is not used in its place.
  assert.equal(canAnswer("chat", { ...here, runs: "api", now: {} }), false);
  assert.equal(canAnswer("notes", { ...here, now: { ...here.now, notes: "off" } }), false);
  assert.equal(canAnswer("notes", { ...here, now: { ...here.now, notes: "local/a" } }), true);
});

test("pictures_are_looked_at_on_this_computer", () => {
  const eyes = { ...here, vision: { id: "v", name: "V" } };
  for (const runs of ["local", "api", "hybrid"]) {
    assert.equal(canSee({ ...eyes, runs, servers }), true);
    assert.equal(canSee({ ...here, runs, servers }), false);
    assert.equal(canSee({ ...eyes, runs, servers, runtime: { backend: "none" } }), false);
  }
  assert.equal(canSee(null), false);
});

const text = readFileSync(new URL("../../kit/src/i18n.ts", import.meta.url), "utf8");

test("every kind of work has a name, a line and a measure", () => {
  assert.deepEqual(Object.keys(USES).sort(), [...ROUTED].sort());
  for (const k of ROUTED) {
    assert.ok(WORK_ICON[k], `${k} has no sign`);
    assert.ok(text.includes(`"runs.kind.${k}": "`), `${k} has no name`);
    assert.ok(text.includes(`"runs.line.${k}": "`), `${k} has no line`);
    assert.ok(text.includes(`"runs.uses.${USES[k]}": "`), `${k} has no measure`);
  }
});

test("a connected model is used in the mode it belongs to", () => {
  assert.equal(modeFor("local", online, null), "api");
  assert.equal(modeFor("local", near, null), "local");
  assert.equal(modeFor("api", home, null), "local");
  assert.equal(modeFor("api", online, ["chat"]), "api");
  assert.equal(modeFor("hybrid", online, null), "hybrid");
  assert.equal(modeFor("local", online, ["chat"]), "hybrid", "the rest stays on this computer");
});

test("a model connected for everything does every kind, equations too", () => {
  const all = { ...nothing, servers, runs: "api" };
  const got = connectedFor(all, here, "s1/small", null);
  assert.deepEqual(got.chat, ["s1/small"]);
  assert.deepEqual(Object.keys(got.routes).sort(), ROUTED.filter((k) => k !== "chat").sort());
  assert.deepEqual([...new Set(Object.values(got.routes))], ["s1/small"]);
  // The older ones stay in the chat, beside it.
  assert.deepEqual(connectedFor(allTo("s1/big"), null, "s1/small", null).chat, ["s1/big", "s1/small"]);
  assert.equal(got.chat_model, "s1/small", "new chats begin with it");
});

test("a model connected for some work leaves the rest", () => {
  // *Hybrid* was never used: the rest goes on as in the mode before.
  const fresh = connectedFor({ ...here, runs: "hybrid", servers, chat: ["s1/big"], now: { chat: "s1/big", reading: "s1/big" } }, { ...here, servers }, "s1/big", ["chat"]);
  assert.deepEqual(fresh.chat, ["local/b", "s1/big"]);
  assert.equal(fresh.chat_model, undefined);
  for (const k of KINDS.filter((k) => k !== "chat")) assert.equal(fresh.routes[k], "local", k);
  assert.equal(fresh.routes.equations, "off", "it was in the list and not ticked");
  // It has choices of its own: they stay.
  const own = { ...here, runs: "hybrid", servers, chat: ["local/a"], routes: { notes: "local/a" }, now: { ...here.now, chat: "local/a", notes: "local/a" } };
  assert.equal(connectedFor(own, here, "s1/big", ["digest"]).routes.notes, "local/a");
  assert.deepEqual(connectedFor(own, here, "s1/big", ["digest"]).chat, ["local/a"]);
  // The only model: work that is not ticked does not go to it by itself.
  const api = { ...nothing, servers: [online], runs: "api", now: { chat: "s1/big", notes: "s1/big" } };
  const only = connectedFor(api, api, "s1/big", ["chat"]);
  assert.equal(only.routes.notes, "off");
});

test("what is known of the model for equations", () => {
  const check = (fit) => ({ ok: true, equations: { version: 1, fit, right: 3, of: 4, ms: 2000 } });
  const all = (checks) => allTo("s1/big", { servers: [{ ...online, checks }] });
  assert.equal(equationState(nothing, null, null).is, "none");
  assert.equal(equationState(all({}), null, null).is, "unknown");
  for (const fit of ["suitable", "mistakes", "slow"]) assert.equal(equationState(all({ big: check(fit) }), null, null).is, fit);
  assert.equal(equationState(all({}), "s1/big", null).is, "trying");
  assert.equal(equationState(all({}), "s1/small", null).is, "unknown", "another model is tried");
  assert.equal(equationState(all({}), null, { at: "s1/big", why: "HTTP 401" }).is, "fault");
  assert.equal(equationState(all({ big: check("suitable") }), null, { at: "s1/small", why: "x" }).is, "suitable");
});

test("a model is offered for equations when nothing was said of them, and nothing is sent to it", () => {
  const { equations: _r, ...routes } = allTo("s1/big").routes;
  const { equations: _n, ...now } = allTo("s1/big").now;
  const old = allTo("s1/big", { routes, now });
  const by = equationModel(old);
  assert.deepEqual([by.server.id, by.model, by.offered], ["s1", "big", true]);
  assert.deepEqual(equationState(old, null, null), { is: "offered", model: "big" });
  assert.equal(servedNow(EQUATIONS, old), null, "not before the person says yes");
  assert.equal(equationModel(allTo("s1/big")).offered, false);
  // Switched off, it stays off; with everything on this computer nothing is offered.
  assert.equal(equationState({ ...old, routes: { ...routes, equations: "off" }, now: { ...now, equations: "off" } }, null, null).is, "off");
  assert.equal(equationState({ ...here, servers: [near] }, null, null).is, "off");
  assert.equal(equationState(here, null, null).is, "none");
});

test("limits and tokens are short", () => {
  assert.deepEqual([30_000, 100_000, 0, 55_000].map(limitOf), ["low", "normal", "none", "own"]);
  assert.deepEqual([0, 999, 42_300, 100_000, 999_600, 1_250_000, 2_000_000].map(tokens), ["0", "999", "42k", "100k", "1M", "1.3M", "2M"]);
});
