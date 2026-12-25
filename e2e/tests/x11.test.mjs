// The input of the suites on Linux (lib/x11.mjs), against a stand-in for `xdotool`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { x11, xKey, xModifiers } from "../lib/x11.mjs";

test("keys and modifiers have their X names", () => {
  assert.deepEqual(["Enter", "a", "7", "=", "Escape", "é"].map(xKey), ["Return", "a", "7", "equal", "Escape", "U00e9"]);
  assert.deepEqual(xModifiers(10), ["ctrl", "shift"]);
});

test("a click, a drag's end, a wheel and a shortcut go to the window", async () => {
  const ran = [];
  const w = x11("QuodPaper", (...a) => (ran.push(a.join(" ")), a[0] === "search" ? "11\n42\n" : ""));
  await w.mouse({ type: "mousePressed", x: 10.4, y: 20, button: "right" });
  await w.mouse({ type: "mouseReleased", x: 10, y: 20, button: "right" });
  await w.mouse({ type: "mouseWheel", x: 5, y: 5, deltaY: -240 });
  w.key({ type: "rawKeyDown", key: "f", modifiers: 2 });
  w.key({ type: "keyUp", key: "f", modifiers: 2 });
  assert.deepEqual(ran.slice(1), [
    "mousemove --window 42 10 20 mousedown 3",
    "mousemove --window 42 10 20 mouseup 3",
    "mousemove --window 42 5 5 click --repeat 2 --delay 10 4",
    "keydown ctrl keydown f",
    "keyup f keyup ctrl",
  ]);
});

test("two single clicks at one place are kept apart, a double click is not", async () => {
  const w = x11("QuodPaper", () => "42");
  const click = async (clickCount) => {
    await w.mouse({ type: "mousePressed", x: 1, y: 1, clickCount });
    await w.mouse({ type: "mouseReleased", x: 1, y: 1, clickCount });
  };
  await click(1);
  let from = Date.now();
  await click(2);
  assert.ok(Date.now() - from < 300);
  from = Date.now();
  await click(1);
  assert.ok(Date.now() - from >= 400);
});
