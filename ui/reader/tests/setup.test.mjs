// The setup never writes a setting that was not touched.
import assert from "node:assert/strict";
import { test } from "node:test";

import { shown, writeChosen } from "../src/shell/untouched.ts";

test("a_slow_setting_is_not_overwritten", async () => {
  const written = [];
  const write = async (v) => void written.push(v);
  // Next was pressed while the setting still showed its start value.
  await writeChosen(null, write);
  assert.deepEqual(written, []);
  assert.equal(shown(null, true), true, "when it has loaded, the page shows it");
  await writeChosen(false, write);
  assert.deepEqual(written, [false], "a choice is written, whatever had loaded");
  assert.equal(shown(false, true), false);
});
