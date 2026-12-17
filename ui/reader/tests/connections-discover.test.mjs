// How Discover draws its works (design connections §18.7). Run with `pnpm --filter @electropaper/reader-ui test`
// (Node 24 runs the TypeScript module directly).
import assert from "node:assert/strict";
import { test } from "node:test";

import { KIND_COLOUR, KIND_ORDER, kindsPresent, mostCited, workRadius } from "../src/connections/discoverLook.ts";

const work = (kind, cited_by) => ({ kind, work: { title: "t", cited_by } });

test("more cited is bigger, relative to the most cited kept", () => {
  const small = workRadius(3, 5000, false);
  const mid = workRadius(300, 5000, false);
  const big = workRadius(5000, 5000, false);
  assert.ok(small < mid && mid < big);
  assert.equal(big, 18);
  assert.equal(workRadius(null, 5000, false), 3.5);
  // The same work is drawn bigger when the others are cited less.
  assert.ok(workRadius(300, 400, false) > mid);
});

test("the paper itself is never drawn small", () => {
  assert.ok(workRadius(0, 5000, true) >= 10);
});

test("every kind has its own colour and the legend lists the kinds present", () => {
  assert.equal(new Set(KIND_ORDER.map((k) => KIND_COLOUR[k])).size, KIND_ORDER.length);
  const d = { works: [work("other", 1), work("simulation", 40), work("experimental", 900), work("simulation", 2)] };
  assert.deepEqual(kindsPresent(d), [
    { kind: "simulation", n: 2 },
    { kind: "experimental", n: 1 },
    { kind: "other", n: 1 },
  ]);
  assert.equal(mostCited(d), 900);
});
