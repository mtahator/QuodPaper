import assert from "node:assert/strict";
import { test } from "node:test";

import { colorsOf, filterRows } from "../src/shell/highlights.ts";

const row = (paper, title, page, y, color, category, text, body = "") => ({ paper, title, id: `${paper}${page}${y}`, page, y, kind: "highlight", color, category, text, body });
const rows = [
  row("b", "Steel", 3, 10, "#FFD400", null, "yield stress"),
  row("a", "Wood", 2, 50, "#ffd400", "method", "kiln drying", "how long?"),
  row("a", "Wood", 2, 10, "#5fb236", "result", "carbon stored"),
  row("a", "Wood", 1, 90, "#ffd400", null, null, "check this"),
];

test("highlights are filtered by paper, colour, category and words, in reading order", () => {
  const ids = (f) => filterRows(rows, f).map((r) => `${r.title}:${r.page}:${r.y}`);
  assert.deepEqual(ids({}), ["Steel:3:10", "Wood:1:90", "Wood:2:10", "Wood:2:50"]);
  assert.deepEqual(ids({ paper: "a", color: "#FFD400" }), ["Wood:1:90", "Wood:2:50"]);
  assert.deepEqual(ids({ category: "result" }), ["Wood:2:10"]);
  assert.deepEqual(ids({ words: "HOW kiln" }), ["Wood:2:50"]);
  assert.deepEqual(colorsOf(rows), ["#ffd400", "#5fb236"]);
});
