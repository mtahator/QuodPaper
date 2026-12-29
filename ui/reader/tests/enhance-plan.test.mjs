import assert from "node:assert/strict";
import test from "node:test";

import { canEnhance, enhanceAll, markOf, tally, tokensFor } from "../src/intel/enhance-plan.ts";

const eq = (object, more = {}) => ({ object, page: 1, read: true, latex: "x", check: "compare", looked_by: null, mentions: 0, to_pick: false, ...more });

/** A paper of equations, and what was done with it. */
function paper(known, { yes = true, fails = () => null, stopAt = null } = {}) {
  const did = { read: [], looked: [], asked: [], said: [] };
  let stopped = false;
  const steps = {
    read: async (k) => {
      did.read.push(k.object);
      Object.assign(known.find((x) => x.object === k.object), { read: true, check: k.object.startsWith("easy") ? "sure" : "compare" });
    },
    known: async () => known.map((k) => ({ ...k })),
    ask: async (which) => (did.asked.push(which.length), yes),
    look: async (k) => {
      const e = fails(k.object);
      if (e) throw e;
      did.looked.push(k.object);
      known.find((x) => x.object === k.object).looked_by = "m";
      if (stopAt === k.object) stopped = true;
    },
    stopped: () => stopped,
    at: (...x) => did.said.push(x),
    ends: (e) => e.message === "limit",
  };
  return { did, steps, go: () => (stopped = false) };
}

test("equations are counted by what is known of them", () => {
  const s = tally([eq("a", { check: "sure" }), eq("b"), eq("c", { looked_by: "m", to_pick: true }), eq("d", { read: false })]);
  assert.deepEqual([s.all, s.proven, s.open.length, s.unread.length, s.toPick], [4, 1, 1, 1, 1]);
  assert.equal(markOf(eq("a", { read: false, check: "sure" })), "unread");
  assert.equal(markOf(eq("c", { to_pick: true })), "pick");
  assert.equal(markOf(undefined), "unread");
  assert.deepEqual([canEnhance(eq("b")), canEnhance(eq("b", { looked_by: "m" })), canEnhance(eq("b", { check: "sure" }))], [true, false, false]);
});

test("what a person wrote is never sent", async () => {
  const mine = eq("mine", { edited: true });
  assert.equal(markOf(mine), "edited");
  assert.equal(markOf({ ...mine, check: "sure" }), "sure");
  assert.equal(canEnhance(mine), false);
  assert.equal(tally([mine]).open.length, 0);
  const p = paper([mine, eq("b")]);
  await enhanceAll(p.steps);
  assert.deepEqual([p.did.asked, p.did.looked], [[1], ["b"]]);
});

test("what a person confirmed is never sent, and its mark comes before the app's", async () => {
  const mine = eq("mine", { confirmed: true, to_pick: true });
  assert.equal(markOf(mine), "confirmed");
  assert.equal(markOf({ ...mine, edited: true, check: "sure" }), "confirmed");
  assert.equal(markOf({ ...mine, confirmed: false, check: "sure" }), "sure");
  assert.equal(canEnhance(mine), false);
  const s = tally([mine, eq("b", { check: "sure", confirmed: true })]);
  assert.deepEqual([s.proven, s.open.length, s.toPick], [1, 0, 0], "the word of the reader is not counted as a proof");
  const p = paper([mine, eq("b")]);
  await enhanceAll(p.steps);
  assert.deepEqual([p.did.asked, p.did.looked], [[1], ["b"]]);
});

test("likely right is counted apart, and is no proof", () => {
  const likely = eq("a", { looked_by: "m", likely: true, to_pick: true });
  assert.equal(markOf(likely), "likely");
  assert.equal(markOf({ ...likely, confirmed: true }), "confirmed", "the reader's tick goes over it");
  assert.equal(markOf({ ...likely, check: "sure" }), "sure");
  assert.equal(canEnhance(likely), false);
  const s = tally([likely, eq("b", { check: "sure" }), eq("c")]);
  assert.deepEqual([s.proven, s.likely, s.toPick, s.open.length], [1, 1, 0, 1]);
});

test("one that a model did not look at to the end is asked about again, for less", async () => {
  const half = eq("half", { looked_by: "m", half_looked: true });
  assert.equal(canEnhance(half), true);
  assert.equal(canEnhance({ ...half, edited: true }), false);
  assert.equal(tokensFor([half, eq("b")]), 4_500 + 15_700);
  const p = paper([half, eq("done", { looked_by: "m" })]);
  await enhanceAll(p.steps);
  assert.deepEqual([p.did.asked, p.did.looked], [[1], ["half"]]);
});

test("what was never read is read first, and only the rest is asked about", async () => {
  const p = paper([eq("easy1", { read: false }), eq("hard1", { read: false }), eq("hard2"), eq("done", { check: "sure" })]);
  assert.equal(await enhanceAll(p.steps), "done");
  assert.deepEqual(p.did.read, ["easy1", "hard1"]);
  assert.deepEqual(p.did.asked, [2]);
  assert.deepEqual(p.did.looked, ["hard1", "hard2"]);
});

test("without a yes nothing is sent", async () => {
  const p = paper([eq("a"), eq("b")], { yes: false });
  assert.equal(await enhanceAll(p.steps), "refused");
  assert.deepEqual(p.did.looked, []);
});

test("nothing is asked when reading proves them all", async () => {
  const p = paper([eq("easy1", { read: false })]);
  assert.equal(await enhanceAll(p.steps), "done");
  assert.deepEqual(p.did.asked, []);
});

test("a stop keeps what is done, and a new start goes on from there", async () => {
  const p = paper([eq("a"), eq("b"), eq("c")], { stopAt: "a" });
  assert.equal(await enhanceAll(p.steps), "stopped");
  assert.deepEqual(p.did.looked, ["a"]);
  p.go();
  assert.equal(await enhanceAll(p.steps), "done");
  assert.deepEqual(p.did.looked, ["a", "b", "c"]);
});

test("one fault leaves the others, three in a row or the limit end it", async () => {
  const one = paper([eq("a"), eq("b")], { fails: (o) => (o === "a" ? new Error("busy") : null) });
  assert.equal(await enhanceAll(one.steps), "done");
  assert.deepEqual(one.did.looked, ["b"]);
  let tries = 0;
  const gone = paper(["a", "b", "c", "d"].map((o) => eq(o)), { fails: () => (tries++, new Error("gone")) });
  await assert.rejects(enhanceAll(gone.steps), /gone/);
  assert.equal(tries, 3);
  tries = 0;
  const full = paper([eq("a"), eq("b")], { fails: () => (tries++, new Error("limit")) });
  await assert.rejects(enhanceAll(full.steps), /limit/);
  assert.equal(tries, 1);
});
