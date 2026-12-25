import assert from "node:assert/strict";
import { test } from "node:test";

import { keepsBrowserMenu } from "../src/shell/browser-menu.ts";

test("the browser's own menu opens only where text is written or selected", () => {
  const at = (inside) => ({ closest: (sel) => (inside && sel.includes(inside) ? {} : null) });
  assert.equal(keepsBrowserMenu(at(null), ""), false);
  assert.equal(keepsBrowserMenu(null, " \n"), false);
  assert.equal(keepsBrowserMenu(at("textarea"), ""), true);
  assert.equal(keepsBrowserMenu(at(null), "some words"), true);
});
