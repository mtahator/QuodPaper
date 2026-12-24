import assert from "node:assert/strict";
import { test } from "node:test";

import { KINDS, kindWith, lightOf, routeOf, servedNow, routesFromRows, rowModels, serverModels, tickKind, withRoute } from "../src/shell/where-models.ts";

const servers = [
  { id: "s1", kind: "openai", name: "University", address: "https://gpu.example.org", models: ["big", "small"], has_key: true },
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
