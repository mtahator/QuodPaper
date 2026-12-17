// How Discover draws its works (design connections §18.7). Run with `pnpm --filter @electropaper/reader-ui test`
// (Node 24 runs the TypeScript module directly).
import assert from "node:assert/strict";
import { test } from "node:test";

import { KIND_COLOUR, KIND_ORDER, byWeight, capital, kindsPresent, mostCited, workLabel, workRadius } from "../src/connections/discoverLook.ts";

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

test("a work's short name is its first author and year, else its title cut short", () => {
  assert.equal(workLabel({ title: "Physics-informed neural networks", authors: ["Maziar Raissi", "Paris Perdikaris"], year: 2019 }), "Raissi et al. 2019");
  assert.equal(workLabel({ title: "A paper", authors: ["Raissi, Maziar"], year: 2019 }), "Raissi 2019");
  // No year, or an author that is no name: the title, cut at a word.
  assert.equal(workLabel({ title: "Physics-informed neural networks: a deep learning framework", authors: ["M Raissi"] }), "Physics-informed neural…");
  assert.equal(workLabel({ title: "Short title", authors: ["2019"], year: 2019 }), "Short title");
});

test("a group's works go most cited first, and its name starts with a capital", () => {
  const w = (cited_by, similarity) => ({ work: { title: "", cited_by }, similarity });
  const d = { works: [w(null, 1), w(5, 0.2), w(null, 0.9), w(500, 0.1)] };
  assert.deepEqual(byWeight(d, [1, 2, 3]), [3, 1, 2]);
  assert.equal(capital("building"), "Building");
  assert.equal(capital(""), "");
});
