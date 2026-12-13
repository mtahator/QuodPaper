import assert from "node:assert/strict";
import { test } from "node:test";

import { openTab, session, splitSame, toggleSplit } from "../src/shell/session.ts";

const paper = (id) => ({ id, title: id, original_name: `${id}.pdf` });

test("one paper split shows it twice, each in its own tab", () => {
  openTab(paper("a"));
  toggleSplit();
  assert.equal(session.panes.length, 2);
  const [left, right] = session.panes.map((p) => p.tabs.find((t) => t.id === p.active));
  assert.equal(left.paper.id, "a");
  assert.equal(right.paper.id, "a");
  assert.notEqual(left.id, right.id, "two views of one paper scroll on their own");
  toggleSplit();
  assert.equal(session.panes.length, 1);
});

test("the focused paper opens again beside another", () => {
  openTab(paper("b"));
  toggleSplit();
  assert.equal(session.panes.length, 2);
  splitSame();
  const other = session.panes[0].tabs.find((t) => t.id === session.panes[0].active);
  assert.equal(other.paper.id, "b");
});
