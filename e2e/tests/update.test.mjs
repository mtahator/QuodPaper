import assert from "node:assert/strict";
import { test } from "node:test";

import { lost } from "../update.mjs";

test("an update that keeps everything loses nothing", () => {
  const before = { papers: [{ id: "a", title: "One", tags: ["x"] }, { id: "b", title: null }] };
  // New fields, new entries and another order are no loss.
  assert.deepEqual(lost(before, { papers: [{ id: "b", title: null }, { id: "a", title: "One", tags: ["x"], new: 1 }, { id: "c" }] }), []);
});

test("what is gone or changed is named", () => {
  const before = { papers: [{ id: "a", title: "One" }, { id: "b", title: "Two" }], tags: ["x", "y"] };
  assert.deepEqual(lost(before, { papers: [{ id: "a", title: "Other" }], tags: ["x"] }), ['.papers[0].title: "One" is "Other"', ".papers[1]", '.tags[1]: "y" is undefined']);
});
