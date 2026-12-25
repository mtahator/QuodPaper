import assert from "node:assert/strict";
import { test } from "node:test";

import { fanOut } from "../src/fan-out.ts";

test("one listener at the host serves every part of the window", async (t) => {
  let give = null;
  let starts = 0;
  const on = fanOut(async (g) => {
    starts += 1;
    give = g;
  });
  const failed = [];
  globalThis.reportError = (e) => failed.push(e.message);
  t.after(() => delete globalThis.reportError);
  const seen = [];
  await on(() => {
    throw new Error("broken");
  });
  const [off] = await Promise.all([on((v) => seen.push(`a${v}`)), on((v) => seen.push(`b${v}`))]);
  give(1);
  off();
  give(2);
  assert.equal(starts, 1);
  assert.deepEqual(seen, ["a1", "b1", "b2"]);
  assert.deepEqual(failed, ["broken", "broken"]);
});

test("a listener that could not start is tried again by the next", async () => {
  let starts = 0;
  const on = fanOut(async () => {
    starts += 1;
    if (starts === 1) throw new Error("not yet");
  });
  await assert.rejects(on(() => {}));
  await on(() => {});
  assert.equal(starts, 2);
});
