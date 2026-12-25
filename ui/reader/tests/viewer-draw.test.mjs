// When and in what order the pages are drawn and their words made (viewer/zoom.ts, viewer/words.ts).
import assert from "node:assert/strict";
import { test } from "node:test";

import { layout, placeAt, toScreen } from "../src/viewer/layout.ts";
import { drawable, inTurns, keepOneWord, wordIn } from "../src/viewer/words.ts";
import { SETTLE_MS, waitToDraw } from "../src/viewer/zoom.ts";

test("a_press_is_drawn_at_once_and_a_gesture_when_it_ends", () => {
  assert.equal(waitToDraw(true, Number.POSITIVE_INFINITY), 0);
  assert.equal(waitToDraw(true, 1000), 0);
  // A key held down gives sizes one after the other, as the wheel does.
  assert.equal(waitToDraw(true, 40), SETTLE_MS);
  assert.equal(waitToDraw(false, 1000), SETTLE_MS);
});

/** Turns run by hand; every piece of work takes 2 ms on a clock of its own. */
function byHand() {
  const turns = [];
  let time = 0;
  const made = [];
  const add = inTurns((t) => turns.push(t), () => time, 5);
  const job = (name, pieces, priority) => add({ priority: () => priority(), some: () => ((time += 2), made.push(name), --pieces === 0) });
  return { turns, made, job, turn: () => turns.shift()?.() };
}

test("words_are_made_in_short_turns_the_page_in_view_first", () => {
  const { made, job, turn, turns } = byHand();
  let far = 900;
  job("next", 4, () => far);
  job("view", 4, () => 1);
  turn();
  assert.deepEqual(made, ["view", "view", "view"], "a turn ends after its time");
  // The reader goes to the other page: its words are next.
  far = 0;
  turn();
  assert.deepEqual(made.slice(3), ["next", "next", "next"]);
  while (turns.length) turn();
  assert.equal(made.length, 8);
});

test("a_page_that_is_gone_gets_no_words", () => {
  const { made, job, turn, turns } = byHand();
  const stop = job("gone", 10, () => 0);
  turn();
  stop();
  while (turns.length) turn();
  assert.equal(made.length, 3);
});

test("the_page_read_is_kept_over_two_pages_and_back", () => {
  const sizes = Array.from({ length: 14 }, () => ({ width: 595, height: 842 }));
  const [one, two] = [layout(sizes, 1.5, "continuous", 1000, 1), layout(sizes, 0.75, "two_page", 1000, 1)];
  // In every row, left (odd) and right (even) pages.
  for (const page of [1, 7, 8, 14]) {
    const read = placeAt(one, toScreen(one, page, 0, 300).y, null);
    assert.equal(read.page, page);
    const beside = placeAt(two, toScreen(two, read.page, 0, read.y).y, read.page);
    assert.deepEqual([beside.page, Math.round(beside.y)], [page, 300]);
  }
  // Scrolled to another row the page asked for says nothing any more.
  assert.equal(placeAt(two, toScreen(two, 5, 0, 100).y, 8).page, 5);
  // In the gap below a row: the top of the next row, not of the page beside.
  const end = two.slots[7];
  assert.deepEqual(placeAt(two, end.top + end.height + 4, 8), { page: 9, y: 0 });
});

test("a_double_click_takes_one_word", (t) => {
  const cut = (s) => s.slice(...wordIn(s));
  assert.deepEqual(["Control", "(Control),", "state-of-the-art.", "\u00abکتاب\u00bb", "x", "—"].map(cut), ["Control", "Control", "state-of-the-art", "کتاب", "x", "—"]);
  // A page of words, and what the web view selected.
  const word = (textContent) => {
    const firstChild = {};
    const span = { textContent, firstChild, contains: (n) => n === firstChild, closest: () => span };
    return span;
  };
  const [before, clicked] = [word("Oriented"), word("(Control)")];
  const select = (startContainer, endContainer) => {
    let now = null;
    globalThis.window = { getSelection: () => ({ rangeCount: 1, isCollapsed: false, getRangeAt: () => ({ startContainer, endContainer }), setBaseAndExtent: (...a) => (now = a) }) };
    keepOneWord(clicked);
    return now;
  };
  t.after(() => delete globalThis.window);
  assert.deepEqual(select(before.firstChild, clicked.firstChild), [clicked.firstChild, 1, clicked.firstChild, 8]);
  assert.equal(select(clicked.firstChild, clicked.firstChild), null, "a right selection is left alone");
});

test("a sign no font has is a space of the same length", () => {
  assert.equal(drawable("a\u0003b"), "a b");
  assert.equal(drawable("\uf8ebx\uf8f6"), " x ");
  assert.equal(drawable("\u{1FFFE}x").length, 3);
  assert.equal(drawable("∑ε 𝑥 مدل"), "∑ε 𝑥 مدل");
});
