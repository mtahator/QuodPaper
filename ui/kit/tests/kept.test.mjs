// What a viewer chose is read back in the formats earlier versions wrote.
import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";

import { AS_TEXT, kept, oneOf } from "../src/kept.ts";

const store = new Map();
beforeEach(() => {
  store.clear();
  globalThis.localStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v), removeItem: (k) => store.delete(k) };
});

test("JSON values and plain words keep their stored form", () => {
  store.set("ep.text-size", "125");
  store.set("ep.density", '"compact"');
  store.set("ep.paper", "sepia");
  assert.equal(kept("ep.text-size", 100, oneOf([100, 125])).read(), 125);
  assert.equal(kept("ep.density", "comfortable", oneOf(["compact"])).read(), "compact");
  const paper = kept("ep.paper", "auto", oneOf(["sepia"]), AS_TEXT);
  assert.equal(paper.read(), "sepia");
  paper.write("sepia");
  assert.equal(store.get("ep.paper"), "sepia");
  kept("ep.left", "outline", () => true).write(null);
  assert.equal(store.get("ep.left"), "null");
  assert.equal(kept("ep.left", "outline", () => true).read(), null);
  paper.forget();
  assert.equal(store.has("ep.paper"), false);
});

test("what is not usable gives the fallback", () => {
  store.set("a", "{broken");
  store.set("b", '"other"');
  assert.equal(kept("a", 1, () => true).read(), 1);
  assert.equal(kept("b", "x", oneOf(["x"])).read(), "x");
  assert.equal(kept("none", 2, () => true).read(), 2);
});

test("storage that fails never throws", () => {
  const fail = () => {
    throw new Error("no storage");
  };
  globalThis.localStorage = { getItem: fail, setItem: fail, removeItem: fail };
  const k = kept("k", false, () => true);
  assert.equal(k.read(), false);
  assert.equal(k.read(true), true);
  k.write(true);
  k.forget();
});
