import assert from "node:assert/strict";
import { test } from "node:test";

import { onceEach } from "../src/intel/once.ts";

const later = () => new Promise((r) => setTimeout(r, 0));

/** The work, answered by hand. */
function desk() {
  const calls = [];
  const cancelled = [];
  const each = onceEach(
    (paper, id, again) => new Promise((ok, no) => calls.push({ paper, id, again, ok, no })),
    (id) => {
      cancelled.push(id);
      calls.find((c) => c.id === id).no(new Error("cancelled"));
    },
  );
  return { calls, cancelled, each };
}

test("leaving_the_paper_stops_its_review", async () => {
  const { calls, cancelled, each } = desk();
  each.open(["a", "b"]);
  void each.start("a");
  void each.start("b");
  each.open(["b"]);
  await later();
  assert.deepEqual(cancelled, [calls[0].id], "the other goes on");
  // Opened again, it goes on where it stopped.
  each.open(["a", "b"]);
  void each.start("a");
  assert.equal(calls.length, 3);
});

test("a_paper_is_reviewed_once", async () => {
  const { calls, each } = desk();
  void each.start("a");
  void each.start("a");
  assert.equal(calls.length, 1, "while it runs");
  calls[0].ok();
  await later();
  void each.start("a");
  assert.equal(calls.length, 1, "after it ran");
  void each.start("a", true);
  assert.deepEqual([calls.length, calls[1].again], [2, true]);
});

test("a_paper_opened_again_at_once_is_reviewed", async () => {
  const { calls, each } = desk();
  each.open(["a"]);
  void each.start("a");
  each.open([]);
  each.open(["a"]);
  void each.start("a"); // before the first has ended
  await later();
  assert.equal(calls.length, 2);
  calls[1].ok();
  await later();
  void each.start("a");
  assert.equal(calls.length, 2);
});

test("a_paper_that_was_never_open_is_not_stopped", async () => {
  const { cancelled, each } = desk();
  void each.start("a");
  each.open(["b"]);
  each.open([]);
  assert.deepEqual(cancelled, []);
});
