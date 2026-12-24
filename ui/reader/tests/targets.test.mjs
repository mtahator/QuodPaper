// The numbers strip of a mention's popover (plan 2026-12-12 A4b). Run with
// `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { firstShown, isExtended, stepIndex, targetName, worthShowing } from "../src/intel/targets.ts";

const fig = (number, extra = {}) => ({ number, ...extra });
const at = (page) => ({ object: { page, id: `p${page}-figure-1` } });

test("a mention steps through every thing it names, round at both ends", () => {
  const targets = [fig("2", { panel: "B", ...at(3) }), fig("3", at(4)), fig("S1", { missing: "supplementary" })];
  assert.deepEqual(targets.map(targetName), ["2B", "3", "S1"]);
  assert.equal(stepIndex(0, 1, 3), 1);
  assert.equal(stepIndex(2, 1, 3), 0);
  assert.equal(stepIndex(0, -1, 3), 2);
  assert.equal(stepIndex(0, 1, 1), 0);
});

test("Extended Data is named as it is printed", () => {
  assert.equal(targetName(fig("ED1", { panel: "a" })), "1a");
  assert.equal(isExtended(fig("ED1")), true);
  assert.equal(isExtended(fig("S1")), false);
});

test("the popover opens on the first thing in the paper; material outside it still gets an underline", () => {
  assert.equal(firstShown([fig("S2", { missing: "supplementary" }), fig("4", at(5))]), 1);
  assert.equal(firstShown([fig("S2", { missing: "supplementary" })]), 0);
  assert.equal(worthShowing([fig("S2", { missing: "supplementary" })]), true);
  assert.equal(worthShowing([fig("9")]), false);
  assert.equal(worthShowing(undefined), false);
});
