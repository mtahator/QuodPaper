import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { canAnswer, canSee, connectedFor, custom, doneHere, EQUATIONS, equationModel, equationState, everything, KINDS, kindWith, lightOf, limitOf, mainModel, modeOf, ROUTED, routeOf, servedNow, routesFromRows, rowModels, serverModels, tickKind, tokens, USES, withRoute } from "../src/shell/where-models.ts";

const servers = [
  { id: "s1", kind: "openai", name: "University", address: "https://api.example.com", models: ["big", "small"], has_key: true },
  { id: "s2", kind: "ollama", name: "Ollama", address: "http://localhost:11434", models: [], has_key: false },
];

test("server models are offered with their server's name", () => {
  assert.deepEqual(serverModels(servers), [
    ["s1/big", "big · University"],
    ["s1/small", "small · University"],
  ]);
});

test("the light of a model says what its check found", () => {
  const s = { ...servers[0], checks: { big: { ok: false, error: "HTTP 401: invalid key" }, small: { ok: true } } };
  const none = new Set();
  assert.equal(lightOf(servers[0], "big", none), "off");
  assert.equal(lightOf(s, "big", none), "failed");
  assert.equal(lightOf(s, "small", none), "ok");
  assert.equal(lightOf(s, "big", new Set(["s1/big"])), "loading");
  // One that failed is not chosen by itself.
  assert.equal(routeOf("chat", "hybrid", {}, [s]), "s1/small");
});

test("the chat shows the model that answers it", () => {
  const all = (runs, routes = {}) => ({ runs, routes, servers });
  assert.equal(servedNow("chat", null), null);
  assert.equal(servedNow("chat", all("local")), null);
  assert.equal(servedNow("chat", all("hybrid", { chat: "local" })), null);
  assert.equal(servedNow("chat", all("hybrid")).model, "big");
  // A model's name may hold a slash.
  const s = [{ ...servers[0], models: ["lab/big"] }];
  assert.equal(servedNow("chat", { runs: "api", routes: {}, servers: s }).model, "lab/big");
});

test("picking a model in the chat moves the chat alone", () => {
  const where = (c, kinds = KINDS) => Object.fromEntries(kinds.map((k) => [k, routeOf(k, c.runs, c.routes, servers)]));
  const others = KINDS.filter((k) => k !== "chat");
  const to = `${servers[0].id}/big`;
  for (const runs of ["local", "api", "hybrid"])
    for (const routes of [{}, { digest: to }, { reading: "local" }])
      for (const pick of [to, "local"]) {
        const next = kindWith("chat", pick, runs, routes, servers);
        assert.equal(where(next).chat, pick, `${runs} ${pick}`);
        assert.deepEqual(where(next, others), where({ runs, routes }, others), `${runs} ${JSON.stringify(routes)} ${pick}`);
      }
  assert.equal(kindWith("chat", "local", "local", {}, servers).runs, "local");
});

test("each kind of work goes where the switch and its route say", () => {
  assert.equal(routeOf("chat", "local", { chat: "s1/big" }, servers), "local");
  assert.equal(routeOf("explain", "api", {}, servers), "s1/big");
  assert.equal(routeOf("explain", "api", { explain: "local" }, servers), "s1/big", "API only: nothing stays here");
  assert.equal(routeOf("chat", "hybrid", {}, servers), "s1/big");
  assert.equal(routeOf("explain", "hybrid", {}, servers), "local");
  assert.equal(routeOf("explain", "hybrid", { explain: "s1/small" }, servers), "s1/small");
  assert.equal(routeOf("chat", "hybrid", {}, []), "local", "no server: here");
});

test("a route equal to the default is not kept", () => {
  assert.deepEqual(withRoute("chat", "s1/big", "hybrid", {}, servers), {});
  assert.deepEqual(withRoute("chat", "local", "hybrid", {}, servers), { chat: "local" });
  assert.deepEqual(withRoute("explain", "s1/small", "hybrid", { chat: "local" }, servers), { chat: "local", explain: "s1/small" });
});

test("models named when a server is added get the kinds of work ticked for them", () => {
  const rows = [
    { model: " moonshotai/kimi-k2 ", kinds: ["reading", "chat"] },
    { model: "anthropic/claude-opus-5.5", kinds: ["explain"] },
    { model: "", kinds: ["notes"] },
    { model: "moonshotai/kimi-k2", kinds: [] },
  ];
  assert.deepEqual(rowModels(rows), ["moonshotai/kimi-k2", "anthropic/claude-opus-5.5"]);
  assert.deepEqual(routesFromRows("s3", rows, { links: "local" }), {
    links: "local",
    reading: "s3/moonshotai/kimi-k2",
    chat: "s3/moonshotai/kimi-k2",
    explain: "s3/anthropic/claude-opus-5.5",
  });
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

test("a model picked for understanding papers moves that work alone", () => {
  // Everything here: only papers are read on the server, the chat stays.
  const up = kindWith("digest", "s1/big", "local", {}, servers);
  assert.equal(up.runs, "hybrid");
  for (const k of KINDS) assert.equal(routeOf(k, up.runs, up.routes, servers), k === "digest" ? "s1/big" : "local");
  // And back, from everything on the server.
  const down = kindWith("digest", "local", "api", {}, servers);
  for (const k of KINDS) assert.equal(routeOf(k, down.runs, down.routes, servers), k === "digest" ? "local" : "s1/big");
});

const nothing = { runtime: { backend: "none" }, models: [], order: [], servers: [], runs: "local", routes: {} };
const here = { ...nothing, runtime: { backend: "cpu" }, models: [{ id: "m", kind: "chat" }] };

test("a_model_on_this_computer_answers_everything", () => {
  assert.equal(canAnswer("reading", null), false);
  assert.ok(KINDS.every((k) => canAnswer(k, here)));
  // A model without a program to run it, a program without a model, a model of another kind.
  assert.equal(canAnswer("chat", { ...here, runtime: { backend: "none" } }), false);
  assert.equal(canAnswer("chat", { ...here, models: [] }), false);
  assert.equal(canAnswer("chat", { ...here, models: [{ id: "e", kind: "embedding" }] }), false);
  // A server that is there but not used.
  assert.equal(canAnswer("chat", { ...nothing, servers }), false);
});

test("a_server_alone_answers_everything", () => {
  const served = { ...nothing, runs: "api", servers };
  assert.ok(KINDS.every((k) => canAnswer(k, served)));
  // No model offered, or none that passed its check: only what is on this computer.
  const failed = [{ ...servers[0], models: ["big"], checks: { big: { ok: false } } }];
  for (const s of [[], [servers[1]], failed]) {
    assert.equal(canAnswer("reading", { ...served, servers: s }), false);
    assert.equal(canAnswer("reading", { ...here, runs: "api", servers: s }), true);
  }
});

test("in_hybrid_each_kind_goes_its_own_way", () => {
  const served = { ...nothing, runs: "hybrid", servers };
  assert.deepEqual(
    KINDS.filter((k) => canAnswer(k, served)),
    ["chat", "reading"],
  );
  assert.equal(canAnswer("digest", { ...served, routes: { digest: "s1/big" } }), true);
  assert.equal(canAnswer("reading", { ...served, routes: { reading: "local" } }), false);
  assert.ok(KINDS.every((k) => canAnswer(k, { ...here, runs: "hybrid", servers })));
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

test("equations go to a server only when the person picked one", () => {
  const servers = [{ id: "s1", name: "S", models: ["big"] }];
  for (const runs of ["local", "hybrid", "api"]) assert.equal(routeOf(EQUATIONS, runs, {}, servers), "local", runs);
  assert.ok(!KINDS.includes(EQUATIONS), '"all work" leaves them out');
  assert.equal(routeOf(EQUATIONS, "api", { equations: "s1/big" }, servers), "s1/big");
  assert.equal(routeOf(EQUATIONS, "local", { equations: "s1/big" }, servers), "local");
  assert.deepEqual(withRoute(EQUATIONS, "local", "api", { equations: "s1/big" }, servers), {}, "and can be taken back");
  assert.equal(servedNow(EQUATIONS, { runs: "api", routes: {}, servers }), null);
});

const text = readFileSync(new URL("../../kit/src/i18n.ts", import.meta.url), "utf8");

test("every kind of work has a name, a line and a measure", () => {
  assert.deepEqual(Object.keys(USES).sort(), [...ROUTED].sort());
  for (const k of ROUTED) {
    assert.ok(text.includes(`"runs.kind.${k}": "`), `${k} has no name`);
    assert.ok(text.includes(`"runs.line.${k}": "`), `${k} has no line`);
    assert.ok(text.includes(`"runs.uses.${USES[k]}": "`), `${k} has no measure`);
  }
});

const where = (all) => Object.fromEntries(ROUTED.map((k) => [k, routeOf(k, all.runs, all.routes, all.servers)]));

test("a service connected for everything does every kind, equations too", () => {
  const all = { ...nothing, servers, ...connectedFor({ ...nothing, servers }, "s1/small", null) };
  assert.equal(modeOf(all), "everything");
  assert.deepEqual([...new Set(Object.values(where(all)))], ["s1/small"]);
});

test("a service connected before keeps its choices and gets no equations", () => {
  const old = { ...nothing, servers, runs: "api", routes: Object.fromEntries(KINDS.map((k) => [k, "s1/big"])) };
  assert.equal(modeOf(old), "custom");
  assert.equal(where(old).equations, "local");
  // Switching one kind off leaves the others where they are.
  const next = { ...old, ...custom(old, { notes: "local" }) };
  assert.deepEqual(where(next), { ...where(old), notes: "local" });
});

test("a service connected for some work leaves the rest", () => {
  const all = { ...here, servers, ...connectedFor({ ...here, servers }, "s1/big", ["chat", "equations"]) };
  assert.equal(modeOf(all), "custom");
  for (const k of ROUTED) assert.equal(where(all)[k], ["chat", "equations"].includes(k) ? "s1/big" : "local", k);
});

test("the way of running is read from the choices", () => {
  assert.equal(modeOf(null), "local");
  assert.equal(modeOf({ ...nothing, servers }), "local");
  assert.equal(modeOf({ ...nothing, runs: "api" }), "local", "no service: everything is here");
  // Custom stays Custom also when every kind goes to one model.
  const all = { ...nothing, servers, ...everything("s1/big") };
  assert.equal(modeOf({ ...all, ...custom(all) }), "custom");
  assert.equal(mainModel({ ...nothing, servers }), "s1/big");
  assert.equal(mainModel({ ...all, routes: { ...all.routes, chat: "s1/small" } }), "s1/big");
  assert.equal(doneHere("chat", here), true);
  assert.equal(doneHere("chat", nothing), false);
  assert.equal(doneHere(EQUATIONS, here), false);
});

test("what is known of the model for equations", () => {
  const check = (fit) => ({ ok: true, equations: { version: 1, fit, right: 3, of: 4, ms: 2000 } });
  const all = (checks) => ({ ...nothing, servers: [{ ...servers[0], checks }], ...everything("s1/big") });
  assert.equal(equationState(nothing, null, null).is, "none");
  assert.equal(equationState(all({}), null, null).is, "unknown");
  for (const fit of ["suitable", "mistakes", "slow"]) assert.equal(equationState(all({ big: check(fit) }), null, null).is, fit);
  assert.equal(equationState(all({}), "s1/big", null).is, "trying");
  assert.equal(equationState(all({}), "s1/small", null).is, "unknown", "another model is tried");
  assert.equal(equationState(all({}), null, { at: "s1/big", why: "HTTP 401" }).is, "fault");
  assert.equal(equationState(all({ big: check("suitable") }), null, { at: "s1/small", why: "x" }).is, "suitable");
});

test("a service of an older version is offered for equations, and nothing is sent to it", () => {
  // The settings as 0.3.0 leaves them: every kind of work it knew, and no word of equations.
  const old = { ...nothing, servers, runs: "api", routes: Object.fromEntries(KINDS.map((k) => [k, "s1/big"])) };
  const by = equationModel(old);
  assert.deepEqual([by.server.id, by.model, by.offered], ["s1", "big", true]);
  assert.deepEqual(equationState(old, null, null), { is: "offered", model: "big" });
  assert.equal(servedNow(EQUATIONS, old), null, "not before the person says yes");
  const yes = { ...old, routes: { ...old.routes, equations: "s1/big" } };
  assert.equal(equationModel(yes).offered, false);
  assert.equal(equationState(yes, null, null).is, "unknown", "tried first");
});

test("equations that the person switched off stay off", () => {
  const old = { ...nothing, servers, runs: "api", routes: Object.fromEntries(KINDS.map((k) => [k, "s1/big"])) };
  const off = { ...old, ...custom(old, { equations: "local" }) };
  assert.equal(equationState(off, null, null).is, "off");
  // Another change afterwards does not bring the offer back, and one before does not end it.
  assert.equal(equationState({ ...off, ...custom(off, { notes: "local" }) }, null, null).is, "off");
  assert.equal(equationState({ ...old, ...custom(old, { notes: "local" }) }, null, null).is, "offered");
  // Not ticked when the service was connected.
  assert.equal(equationState({ ...here, servers, ...connectedFor({ ...here, servers }, "s1/big", ["chat"]) }, null, null).is, "off");
  // All work on this computer.
  assert.equal(equationState({ ...old, runs: "local" }, null, null).is, "off");
  assert.equal(equationState({ ...old, servers: [] }, null, null).is, "none");
});

test("limits and tokens are short", () => {
  assert.deepEqual([30_000, 100_000, 0, 55_000].map(limitOf), ["low", "normal", "none", "own"]);
  assert.deepEqual([0, 999, 42_300, 100_000, 999_600, 1_250_000, 2_000_000].map(tokens), ["0", "999", "42k", "100k", "1M", "1.3M", "2M"]);
});
