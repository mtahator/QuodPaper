// Groups of tools that fold when there is no room (design language §17.21).

import assert from "node:assert/strict";
import { test } from "node:test";

import { firstFit } from "../src/fold.ts";

test("only_as_many_groups_fold_as_it_takes", () => {
  const need = [600, 460, 350, 280];
  const at = (room) => firstFit(3, room, (n) => need[n]);
  assert.equal(at(700), 0);
  assert.equal(at(600), 0);
  assert.equal(at(599), 1);
  assert.equal(at(400), 2);
  assert.equal(at(300), 3);
  assert.equal(at(100), 3, "with no room at all everything folds");
});

test("a_step_after_the_one_that_fits_is_not_built", () => {
  const asked = [];
  firstFit(3, 460, (n) => (asked.push(n), [600, 460, 350][n]));
  assert.deepEqual(asked, [0, 1]);
});
