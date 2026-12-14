import assert from "node:assert/strict";
import { test } from "node:test";

import { openTab, session, showInOther, splitSame, toggleSplit } from "../src/shell/session.ts";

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
  assert.deepEqual(session.panes[0].tabs.map((t) => t.paper.id), ["a"], "joined, a paper open in both is one tab again");
});

test("split with several papers open shows the one being read in both panes", () => {
  openTab(paper("c"));
  openTab(paper("a"));
  toggleSplit();
  const [left, right] = session.panes;
  assert.equal(left.tabs.find((t) => t.id === left.active).paper.id, "a");
  assert.equal(right.tabs.find((t) => t.id === right.active).paper.id, "a");
  assert.ok(left.tabs.some((t) => t.paper.id === "c"), "the other papers stay where they were");
  showInOther(0, left.tabs.find((t) => t.paper.id === "c").id);
  assert.equal(right.tabs.find((t) => t.id === right.active).paper.id, "c", "a tab opens in the other pane too");
  assert.ok(left.tabs.some((t) => t.paper.id === "c"));
  toggleSplit();
  assert.deepEqual(session.panes[0].tabs.map((t) => t.paper.id).sort(), ["a", "c"]);
});

test("the focused paper opens again beside another", () => {
  openTab(paper("b"));
  toggleSplit();
  assert.equal(session.panes.length, 2);
  splitSame();
  const other = session.panes[0].tabs.find((t) => t.id === session.panes[0].active);
  assert.equal(other.paper.id, "b");
});
