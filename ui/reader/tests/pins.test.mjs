import assert from "node:assert/strict";
import { test } from "node:test";

import { added, drawWidth, readPins, removed, sameThing, toggled } from "../src/intel/pins.ts";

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
