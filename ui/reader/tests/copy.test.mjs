// Every copy says how it went.
import assert from "node:assert/strict";
import { test } from "node:test";

import { copySays } from "../src/text/copy-says.ts";

const words = { done: "Copied", failed: "Could not copy" };

test("a_failed_copy_is_said", async () => {
  const said = [];
  const say = (x) => said.push(x);
  assert.equal(await copySays(() => Promise.reject(new Error("denied")), words, say), false);
  assert.equal(await copySays(() => undefined.writeText("x"), words, say), false, "no clipboard at all");
  assert.equal(await copySays(() => Promise.resolve(), words, say), true);
  assert.deepEqual(said, ["Could not copy", "Could not copy", "Copied"]);
});

test("the_copy_starts_in_the_click", () => {
  let started = false;
  void copySays(async () => void (started = true), words, () => {});
  assert.equal(started, true);
});
