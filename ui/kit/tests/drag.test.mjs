// A drag ends when the pointer is let go and when it is taken away, and then hears nothing more.
import assert from "node:assert/strict";
import { test } from "node:test";

import { followPointer } from "../src/drag.ts";

test("moves are followed until pointerup or pointercancel", () => {
  for (const last of ["pointerup", "pointercancel"]) {
    const target = new EventTarget();
    const seen = [];
    followPointer({ move: () => seen.push("move"), end: (_, cancelled) => seen.push(cancelled ? "cancelled" : "up") }, target);
    for (const type of ["pointermove", last, "pointermove", "pointerup"]) target.dispatchEvent(new Event(type));
    assert.deepEqual(seen, ["move", last === "pointerup" ? "up" : "cancelled"]);
  }
});
