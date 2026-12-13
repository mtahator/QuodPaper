import assert from "node:assert/strict";
import { test } from "node:test";

import { added, drawWidth, removed, sameThing, toggled } from "../src/intel/pins.ts";

const fig = { title: "Figure 2", icon: "image", page: 3, y: 100, file: { hash: "h1", size: 1, media_type: "application/pdf" }, rect: { page: 3, x0: 10, y0: 100, x1: 300, y1: 400 } };
const ref = { title: "[12]", icon: "quote", page: 9, y: 50, text: "A. Author, 2020." };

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
