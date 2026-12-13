import assert from "node:assert/strict";
import { test } from "node:test";

import { asksSomething, topOf } from "../src/intel/reading.ts";

test("a quoted point goes to the top of its passage on its page", () => {
  const quads = [
    { page: 2, p: [{ x: 0, y: 300 }, { x: 9, y: 300 }, { x: 9, y: 312 }, { x: 0, y: 312 }] },
    { page: 3, p: [{ x: 0, y: 40 }, { x: 9, y: 40 }, { x: 9, y: 52 }, { x: 0, y: 52 }] },
    { page: 2, p: [{ x: 0, y: 280 }, { x: 9, y: 280 }, { x: 9, y: 292 }, { x: 0, y: 292 }] },
  ];
  assert.equal(topOf(quads, 2), 280);
  assert.equal(topOf(quads, 5), 0);
});

test("quick read is offered for questions, not for words", () => {
  assert.equal(asksSomething("dropout"), false);
  assert.equal(asksSomething("  "), false);
  assert.equal(asksSomething("Which datasets"), true);
  assert.equal(asksSomething("effect of swirl on flames"), true);
  assert.equal(asksSomething("swirl flames?"), true);
});
