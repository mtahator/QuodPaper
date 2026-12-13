// Import from Zotero (plan C2): collections are shown as a tree. Run with
// `pnpm --filter @electropaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { tree } from "../src/shell/zotero-tree.ts";

test("Zotero collections are shown as a tree, parents first and names in order", () => {
  const rows = tree([
    { key: "B", name: "History", parent: "A", items: 1 },
    { key: "A", name: "Computing", parent: null, items: 2 },
    { key: "C", name: "Art", parent: null, items: 0 },
    { key: "D", name: "Orphan", parent: "GONE", items: 0 },
  ]);
  assert.deepEqual(
    rows.map((r) => [r.c.name, r.depth]),
    [
      ["Art", 0],
      ["Computing", 0],
      ["History", 1],
      ["Orphan", 0],
    ],
  );
});
