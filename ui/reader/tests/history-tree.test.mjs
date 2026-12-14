import assert from "node:assert/strict";
import { test } from "node:test";

import { branchesAt, lineOf, rowsOf } from "../src/history/tree.ts";

// a(1) b(2) c(3); back to 1; d(4) on 1; e(5) on 4.
const steps = [
  { step: 1, parent: 0, at_ms: 10 },
  { step: 2, parent: 1, at_ms: 20 },
  { step: 3, parent: 2, at_ms: 30 },
  { step: 4, parent: 1, at_ms: 40 },
  { step: 5, parent: 4, at_ms: 50 },
];

test("the line runs from the paper as opened through the state to the end of its branch", () => {
  assert.deepEqual(lineOf({ head: 5, steps }), [0, 1, 4, 5]);
  assert.deepEqual(lineOf({ head: 4, steps }), [0, 1, 4, 5], "Redo goes on to 5");
  assert.deepEqual(lineOf({ head: 1, redo: 2, steps }), [0, 1, 2, 3], "the branch Redo goes back to");
  assert.deepEqual(lineOf({ head: 0, steps: [] }), [0]);
});

test("rows say what is done, the state and what was undone, and where it branches", () => {
  const rows = rowsOf({ head: 4, steps });
  assert.deepEqual(
    rows.map((r) => [r.step, r.state, r.branches]),
    [
      [0, "done", 0],
      [1, "done", 1],
      [4, "current", 0],
      [5, "after", 0],
    ],
  );
});

test("the other branches are listed by their end", () => {
  assert.deepEqual(
    branchesAt({ head: 5, steps }, 1).map((b) => [b.tip, b.steps]),
    [[3, 2]],
  );
  assert.deepEqual(branchesAt({ head: 3, steps }, 1).map((b) => [b.tip, b.steps]), [[5, 2]]);
  assert.deepEqual(branchesAt({ head: 5, steps }, 4), []);
});
