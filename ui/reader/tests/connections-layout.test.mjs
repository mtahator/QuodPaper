// The connections map's layout (Stage E10). Run with `pnpm --filter @electropaper/reader-ui test`
// (Node 24 runs the TypeScript module directly).
import assert from "node:assert/strict";
import { test } from "node:test";

import { layout } from "../src/connections/layout.ts";

const ids = ["a", "b", "c", "d", "e", "f"];
const links = [
  { a: "a", b: "b", weight: 1 },
  { a: "c", b: "d", weight: 1 },
];

test("map papers stay in the box and the same library draws the same map", () => {
  const one = layout(ids, links, 400, 300);
  const two = layout(ids, links, 400, 300);
  assert.deepEqual(one, two);
  for (const p of one) {
    assert.ok(p.x >= 20 && p.x <= 380 && p.y >= 20 && p.y <= 280, JSON.stringify(p));
  }
});

test("connected papers are drawn nearer than unconnected ones", () => {
  const at = new Map(layout(ids, links, 400, 300).map((p) => [p.id, p]));
  const d = (x, y) => Math.hypot(at.get(x).x - at.get(y).x, at.get(x).y - at.get(y).y);
  assert.ok(d("a", "b") < d("a", "e"), `${d("a", "b")} vs ${d("a", "e")}`);
  assert.ok(d("c", "d") < d("c", "f"));
});
