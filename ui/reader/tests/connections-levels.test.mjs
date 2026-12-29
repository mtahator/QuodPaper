// The levels of the library map: nested topics, opened and closed.

import assert from "node:assert/strict";
import { test } from "node:test";

import { levelShown, levelsOf, mapAt, partsOf, reopened } from "../src/connections/levels.ts";
import { inShape } from "../src/connections/view2d.ts";

const field = (name, papers, within) => ({ name, named_by: "title", papers, within, centre: [0, 0, 0], radius: 1 });
const paper = (n) => ({ paper: `p${n}`, at: [n, 0, 0], flat: [n, 0], placed_by_meaning: true });
const map = (fields, finer, n = 13) => ({ papers: Array.from({ length: n }, (_, i) => paper(i)), edges: [], marks: [], not_profiled: [], fields, finer });

// Two broad topics; the first has two parts, one of them two again; paper 12 is in none.
const three = map(
  [field("a", [0, 1, 2, 3, 4, 5, 6]), field("b", [7, 8, 9, 10, 11])],
  [
    { name: "medium", fields: [field("a1", [0, 1, 2, 3], 0), field("a2", [4, 5, 6], 0), field("b", [7, 8, 9, 10, 11], 1)] },
    { name: "detailed", fields: [field("a11", [0, 1], 0), field("a12", [2, 3], 0), field("a2", [4, 5, 6], 1), field("b1", [7, 8], 2), field("b2", [9, 10], 2)] },
  ],
);
const names = (m) => m.fields.map((f) => f.name);

test("a small library offers only the levels that differ", () => {
  assert.deepEqual(levelsOf(three), ["broad", "medium", "detailed"]);
  assert.deepEqual(levelsOf(map([field("a", [0, 1])], [])), ["broad"]);
  assert.deepEqual(levelsOf(map([], [])), []);
  // The level chosen on a large library, on one that has not got it: the next finer, else the finest.
  const two = map(three.fields, [three.finer[0], three.finer[1]].slice(1));
  assert.equal(levelShown(two, "medium"), 1);
  assert.equal(levelShown(map([field("a", [0, 1])]), "detailed"), 0);
  assert.equal(levelShown(three, "medium"), 1);
});

test("another level changes the topics and their colours, never a paper's place", () => {
  const shown = [0, 1, 2].map((l) => mapAt(three, l, []));
  assert.deepEqual(shown.map(names), [["a", "b"], ["a1", "a2", "b"], ["a11", "a12", "a2", "b1", "b2"]]);
  for (const m of shown) {
    assert.deepEqual(m.papers.map((p) => p.flat), three.papers.map((p) => p.flat));
    m.papers.forEach((p, i) => assert.equal(p.field, m.fields.findIndex((f) => f.papers.includes(i)) < 0 ? null : m.fields.findIndex((f) => f.papers.includes(i))));
    assert.equal(m.papers[12].field, null, "a paper in no topic stays in none");
  }
  // One left alone between two levels keeps its colour; parts beside each other differ.
  assert.equal(shown[1].fields[2].hue, shown[0].fields[1].hue);
  assert.notEqual(shown[1].fields[0].hue, shown[1].fields[1].hue);
});

test("a topic opened gives way to its parts, and they to theirs", () => {
  const a = { level: 0, index: 0 };
  assert.deepEqual(names(mapAt(three, 0, [a])), ["a1", "a2", "b"]);
  assert.deepEqual(names(mapAt(three, 0, [a, { level: 1, index: 0 }])), ["a11", "a12", "a2", "b"]);
  // The parts of one the next level leaves whole are those of the level after it.
  assert.deepEqual(partsOf(three, { level: 0, index: 1 }).map((p) => p.level), [2, 2]);
  assert.deepEqual(partsOf(three, { level: 1, index: 1 }), []);
  assert.equal(mapAt(three, 1, []).fields[1].parts, 0);
});

test("an opened topic is found again on the map made after it, or closed", () => {
  const grown = { ...three, fields: [three.fields[1], field("a", [0, 1, 2, 3, 4, 5, 6, 12])], finer: three.finer.map((l) => ({ ...l, fields: l.fields.map((f) => ({ ...f, within: l.name === "medium" ? 1 - f.within : f.within })) })) };
  assert.deepEqual(reopened(three, grown, { level: 0, index: 0 }), { level: 0, index: 1 });
  assert.equal(reopened(three, map([field("x", [0, 7, 8, 9])], []), { level: 0, index: 0 }), null);
});

test("a click on a topic's shape is told from one beside it", () => {
  const ring = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }, { x: 0, y: 100 }];
  assert.ok(inShape({ x: 50, y: 50 }, ring, 10));
  assert.ok(inShape({ x: 108, y: 50 }, ring, 10));
  assert.ok(!inShape({ x: 120, y: 50 }, ring, 10));
  assert.ok(inShape({ x: 5, y: 5 }, [{ x: 0, y: 0 }], 10));
});
