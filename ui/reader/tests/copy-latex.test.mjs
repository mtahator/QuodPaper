// Each row of the table in docs/design/plan-0.3.1.md, phase 4.
import assert from "node:assert/strict";
import test from "node:test";

import { saysAfterCopy, saysAfterEnhance } from "../src/intel/copy-latex-says.ts";

const open = { check: "compare", looked_by: null };
const says = (e, is) => {
  const s = saysAfterCopy(e, { is, model: "m" });
  return [s.key, s.button];
};

test("a proven formula is only said to be copied", () => {
  for (const is of ["none", "suitable", "mistakes"]) assert.deepEqual(says({ check: "sure", looked_by: "m" }, is), ["intel.copied_latex", null]);
});

test("nor is there more to say of one the reader confirmed", () => {
  for (const is of ["none", "suitable", "mistakes"]) assert.deepEqual(says({ ...open, confirmed: true, edited: true }, is), ["intel.copied_latex", null]);
});

test("nor of one that is likely right", () => {
  for (const is of ["none", "suitable", "mistakes"]) assert.deepEqual(says({ ...open, looked_by: "m", likely: true }, is), ["intel.copied_latex", null]);
  assert.deepEqual(saysAfterEnhance("a", { check: "compare", latex: "a", other: null, likely: true }), { key: "copied.likely_now", button: null });
  assert.deepEqual(saysAfterEnhance("a", { check: "compare", latex: "b", other: "a", likely: true }), { key: "copied.likely_better", button: "copy" });
});

test("an unproven one says so, and offers what can be done", () => {
  assert.deepEqual(says(open, "suitable"), ["copied.not_proven", "enhance"]);
  assert.deepEqual(says(open, "unknown"), ["copied.not_proven", "enhance"]);
  assert.deepEqual(says(open, "none"), ["copied.no_model", "connect"]);
  assert.deepEqual(says(open, "mistakes"), ["copied.unfit.mistakes", "choose"]);
  assert.deepEqual(says(open, "slow"), ["copied.unfit.slow", "choose"]);
  assert.deepEqual(says(open, "offered"), ["copied.not_proven", "enhance"], "a service that nothing was chosen for");
  assert.deepEqual(says(open, "off"), ["copied.no_model", null], "switched off: not offered again");
  assert.deepEqual(says({ ...open, edited: true }, "suitable"), ["copied.edited", null], "what a person wrote is left alone");
  assert.deepEqual(says({ check: "compare", looked_by: "seer" }, "suitable"), ["copied.looked", null]);
});

test("only a proven result is called better", () => {
  assert.deepEqual(saysAfterEnhance("a", { check: "sure", latex: "b", other: null }), { key: "copied.better", button: "copy" });
  assert.deepEqual(saysAfterEnhance("a", { check: "sure", latex: "a", other: null }), { key: "copied.proven_now", button: null });
  assert.deepEqual(saysAfterEnhance("a", { check: "compare", latex: "b", other: "a" }), { key: "copied.changed", button: "compare" });
  assert.deepEqual(saysAfterEnhance("a", { check: "compare", latex: "a", other: null }), { key: "copied.still_not", button: null });
});
