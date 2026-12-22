// The map draws only when asked, or while it turns.
import assert from "node:assert/strict";
import { test } from "node:test";

import { drawLoop } from "../src/connections/loop.ts";

test("an idle drawing asks for no frames", () => {
  const queue = [];
  let drawn = 0;
  let turning = 0;
  const loop = drawLoop(() => (drawn++, turning-- > 0), (f) => queue.push(f), () => (queue.length = 0));
  const run = () => {
    let n = 0;
    while (queue.length && n < 20) queue.shift()(), n++;
    return n;
  };
  assert.equal(run(), 0);
  loop.invalidate();
  loop.invalidate();
  assert.equal(run(), 1, "several changes, one frame");
  turning = 3;
  loop.invalidate();
  assert.equal(run(), 4, "while it turns, then it rests");
  loop.stop();
  loop.invalidate();
  assert.equal(run(), 0);
  assert.equal(drawn, 5);
});
