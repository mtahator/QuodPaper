// The one filter of marks and the chips of places.
import assert from "node:assert/strict";
import { test } from "node:test";

import { passes } from "../src/annotations/filter.ts";
import { chipsByPage } from "../src/shell/chips.ts";

test("a mark passes by colour, category, author, page and words", () => {
  const m = { paper: "p", page: 2, color: "#FFD400", category: "method", author: "A", text: "kiln drying", body: "how long?" };
  assert.ok(passes(m, {}));
  assert.ok(passes(m, { colors: ["#ffd400", "#000000"], category: "method", author: "A", page: 2, words: ["KILN", "long"] }));
  assert.ok(passes(m, { words: ["kiln drying"] }, []), "a phrase stands in one field");
  assert.ok(!passes(m, { words: ["drying how"] }), "and never across two");
  assert.ok(passes(m, { words: ["reply"] }, ["a reply"]));
  for (const f of [{ paper: "q" }, { page: 3 }, { colors: ["#000000"] }, { category: "result" }, { author: "B" }, { words: ["steel"] }]) assert.ok(!passes(m, f), JSON.stringify(f));
});

test("one chip per page of each paper, in order", () => {
  const items = [{ paper: "b", page: 1, n: 1 }, { paper: "a", page: 4, n: 2 }, { paper: "a", page: 2, n: 3 }, { paper: "a", page: 4, n: 4 }];
  assert.deepEqual(chipsByPage(items).map((x) => x.n), [3, 2, 1]);
});
