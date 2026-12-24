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
