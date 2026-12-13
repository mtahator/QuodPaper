import assert from "node:assert/strict";
import { test } from "node:test";

import { routeOf, serverModels, withRoute } from "../src/shell/where-models.ts";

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
