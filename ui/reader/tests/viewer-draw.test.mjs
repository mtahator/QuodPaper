// When and in what order the pages are drawn and their words made (viewer/zoom.ts, viewer/words.ts).
import assert from "node:assert/strict";
import { test } from "node:test";

import { inTurns } from "../src/viewer/words.ts";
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
