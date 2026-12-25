// Finding every reference by itself: in order, one paper at a time, stoppable, and given up when
// the sources cannot be reached.

import assert from "node:assert/strict";
import { test } from "node:test";

import { createFinding } from "../src/references/find.ts";

function finder(count, one = async () => undefined) {
  const asked = [];
  const steps = [];
  const f = createFinding({
    waiting: async () => Array.from({ length: count }, (_, i) => i),
    one: async (paper, index) => {
      asked.push(`${paper}${index}`);
      await one(paper, index, f);
    },
    progress: (p) => steps.push(p),
  });
  return { f, asked, steps };
}

test("every entry is looked up, in order, and the end is told", async () => {
  const { f, asked, steps } = finder(3);
  await f.start("a");
  assert.deepEqual(asked, ["a0", "a1", "a2"]);
  assert.deepEqual(steps.at(-2), { paper: "a", done: 2, of: 3 });
  assert.equal(steps.at(-1), null);
});

test("a stopped paper is not begun again by itself, only when asked", async () => {
  const { f, asked } = finder(5, async (_p, index, x) => {
    if (index === 1) x.stop();
  });
  await f.start("a");
  assert.deepEqual(asked, ["a0", "a1"]);
  await f.start("a");
  assert.equal(asked.length, 2);
  await f.start("a", true);
  assert.equal(asked.length, 4);
});

test("another paper ends the run; the first is taken up again later", async () => {
  let second;
  const { f, asked } = finder(2, async (paper, index, x) => {
    if (paper === "a" && index === 0 && !second) second = x.start("b");
  });
  await f.start("a");
  await second;
  assert.deepEqual(asked, ["a0", "b0", "b1"]);
  await f.start("a");
  assert.deepEqual(asked.slice(3), ["a0", "a1"]);
});

test("three failures one after another end the run; one alone does not", async () => {
  const { f, asked } = finder(9, async (_p, index) => {
    if (index === 0 || index >= 2) throw new Error("no network");
  });
  await f.start("a");
  assert.deepEqual(asked, ["a0", "a1", "a2", "a3", "a4"]);
});

test("the_same_paper_is_looked_up_once", async () => {
  // The paper is renewed with every change of it (a found title, a mark): one round is enough.
  const { f, asked } = finder(4);
  for (let i = 0; i < 5; i++) await f.start("a");
  assert.equal(asked.length, 4);
  // The person's button looks again.
  await f.start("a", true);
  assert.equal(asked.length, 8);
});

test("a run that gave up says why, and is taken up again", async () => {
  const told = [];
  let wait = true;
  const f = createFinding({
    waiting: async () => [0, 1, 2, 3],
    one: async () => {
      if (wait) throw { error: { kind: "sources_wait" } };
    },
    progress: () => undefined,
    gaveUp: (g) => told.push(g),
  });
  await f.start("a");
  assert.deepEqual(told, [null, { paper: "a", why: "wait" }]);
  wait = false;
  await f.start("a");
  assert.deepEqual(told.at(-1), null);
});

test("one source that waits does not hold back the entries the others know", async () => {
  const told = [];
  const known = [];
  const f = createFinding({
    waiting: async () => [0, 1, 2, 3, 4, 5],
    one: async (_p, index) => {
      if (index < 4) throw { error: { kind: "sources_wait" } };
      known.push(index);
    },
    progress: () => undefined,
    gaveUp: (g) => told.push(g),
  });
  await f.start("a");
  assert.deepEqual(known, [4, 5]);
  assert.deepEqual(told, [null, { paper: "a", why: "wait" }]);
});
