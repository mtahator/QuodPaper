// Titles looked up once are asked again after a rename, and a late answer of an earlier request
// is told apart. Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { keptById } from "../src/connections/titles.ts";
import { latest } from "../src/shell/latest.ts";

test("a title is asked once, and again after the paper changed", async () => {
  let title = "Old";
  let asked = 0;
  const titles = keptById(async () => (asked++, title), (id) => id);
  assert.equal(await titles.get("p"), "Old");
  title = "New";
  assert.equal(await titles.get("p"), "Old");
  titles.forget("p");
  assert.equal(await titles.get("p"), "New");
  assert.equal(asked, 2);
});

test("a failed lookup is not kept", async () => {
  let fail = true;
  const titles = keptById(async () => (fail ? Promise.reject(new Error("no")) : "Title"), (id) => `#${id}`);
  assert.equal(await titles.get("p"), "#p");
  fail = false;
  assert.equal(await titles.get("p"), "Title");
});

test("only the newest request counts", () => {
  const start = latest();
  const first = start();
  assert.ok(first());
  const second = start();
  assert.ok(!first());
  assert.ok(second());
});
