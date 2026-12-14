import assert from "node:assert/strict";
import { test } from "node:test";

import { MIN_W, added, dragged, drawWidth, placed, readBox, readPins, removed, sameThing, toggled } from "../src/intel/pins.ts";

const fig = { paper: "p1", title: "Figure 2", icon: "image", page: 3, y: 100, file: { hash: "h1", size: 1, media_type: "application/pdf" }, rect: { page: 3, x0: 10, y0: 100, x1: 300, y1: 400 } };
const ref = { paper: "p1", title: "[12]", icon: "quote", page: 9, y: 50, text: "A. Author, 2020." };

test("the same thing pinned twice is one pin", () => {
  let list = added([], { ...fig, id: "a" });
  list = added(list, { ...fig, id: "b" });
  list = added(list, { ...ref, id: "c" });
  list = added(list, { ...ref, id: "d" });
  assert.deepEqual(list.map((p) => p.id), ["a", "c"]);
  assert.ok(!sameThing(fig, { ...fig, rect: { ...fig.rect, page: 4 } }));
});

test("pins close and fold one by one", () => {
  const list = [{ ...fig, id: "a" }, { ...ref, id: "c" }];
  assert.deepEqual(removed(list, "a").map((p) => p.id), ["c"]);
  assert.equal(toggled(list, "c")[1].collapsed, true);
  assert.equal(toggled(toggled(list, "c"), "c")[1].collapsed, false);
});

test("a pinned picture is drawn again, sharper, when the pane is zoomed", () => {
  assert.equal(drawWidth(300, 1, 1), 400);
  assert.equal(drawWidth(300, 2, 1.5), 1000);
  assert.equal(drawWidth(300, 1, 1), drawWidth(320, 1, 1), "small changes do not draw again");
  assert.equal(drawWidth(2000, 4, 2), 2400, "with a limit");
});

test("pins are kept for every paper and read back", () => {
  const list = added(added([], { ...fig, id: "a" }), { ...ref, paper: "p2", paperTitle: "Other", id: "b" });
  const back = readPins(JSON.stringify(list));
  assert.deepEqual(back.map((p) => [p.id, p.paper]), [["a", "p1"], ["b", "p2"]]);
  assert.equal(back[1].paperTitle, "Other");
  assert.ok(!sameThing(ref, { ...ref, paper: "p2" }), "the same words from another paper are another pin");
  assert.deepEqual(readPins("not json"), []);
  assert.deepEqual(readPins(JSON.stringify([{ id: "x" }, null, 3])), [], "what is not a pin is left out");
});

test("the pin window stays clear of the scroll bars, moves by its head and resizes from any edge", () => {
  const area = { w: 1000, h: 700 }; // the page without its scroll bars
  const dock = placed(null, area);
  assert.ok(dock.x + dock.w <= area.w - 8 && dock.y + dock.h <= area.h - 8, "docked, a gap before the scroll bars");
  assert.equal(dock.w, 340);
  const moved = dragged(dock, "move", -5000, 5000, area);
  assert.deepEqual([moved.x, moved.y + moved.h], [8, 692], "moved, it stays inside");
  const wider = dragged({ x: 400, y: 100, w: 300, h: 300 }, "w", -100, 0, area);
  assert.deepEqual([wider.x, wider.w], [300, 400], "pulled from the left edge, the right edge stays");
  const taller = dragged({ x: 400, y: 100, w: 300, h: 300 }, "n", 0, -500, area);
  assert.deepEqual([taller.y, taller.h], [8, 392], "pulled from the top, not past the area");
  const small = dragged({ x: 400, y: 100, w: 300, h: 300 }, "se", -900, -900, area);
  assert.equal(small.w, MIN_W, "never smaller than its controls");
  assert.deepEqual(placed({ x: 900, y: 600, w: 300, h: 300 }, area), { x: 692, y: 392, w: 300, h: 300 }, "a smaller page brings it back inside");
  assert.equal(readBox("{bad"), null);
});
