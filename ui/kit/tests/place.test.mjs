// A floating thing never leaves the window, and never covers its anchor while there is room.
import assert from "node:assert/strict";
import { test } from "node:test";

import { place } from "../src/place.ts";

const view = { w: 1000, h: 700 };
const box = (left, top, w = 40, h = 16) => ({ left, top, right: left + w, bottom: top + h });
const covers = (a, p, s) => p.left < a.right && p.left + s.w > a.left && p.top < a.bottom && p.top + s.h > a.top;

test("nothing leaves the window, and the anchor is free while there is room", () => {
  const sizes = [{ w: 420, h: 360 }, { w: 490, h: 40 }, { w: 320, h: 200 }];
  for (const s of sizes)
    for (let x = 0; x <= 960; x += 60)
      for (let y = 0; y <= 684; y += 36) {
        const a = box(x, y);
        const p = place(a, s, view);
        const at = `${s.w}x${s.h} at ${x},${y}: ${p.side} ${p.left},${p.top}`;
        assert.ok(p.left >= 0 && p.left + s.w <= view.w && p.top >= 0 && p.top + s.h <= view.h, at);
        const room = a.bottom + 8 + s.h <= 692 || a.top - 8 - s.h >= 8 || a.right + 8 + s.w <= 992 || a.left - 8 - s.w >= 8;
        if (room) assert.ok(!covers(a, p, s), `covers ${at}`);
      }
});

test("the preferred sides are tried in order, between the bars", () => {
  const s = { w: 100, h: 40 };
  assert.deepEqual(place(box(500, 300), s, view, { prefer: ["above", "below"] }), { side: "above", left: 470, top: 252, room: 284 });
  assert.equal(place(box(500, 90), s, { ...view, top: 60 }, { prefer: ["above", "below"] }).side, "below");
  assert.equal(place(box(500, 300), s, view, { prefer: ["right"] }).left, 548);
  assert.equal(place(box(500, 300), s, view, { align: "start" }).left, 500);
});

test("with no room anywhere it is still inside the window", () => {
  const p = place(box(10, 100, 980, 500), { w: 420, h: 360 }, view);
  assert.equal(p.side, "over");
  assert.ok(p.left >= 8 && p.top >= 8 && p.top + 360 <= 692);
});
