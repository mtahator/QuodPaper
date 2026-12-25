// The Library answers a click at once and typing once; an old answer never replaces a new one.
import assert from "node:assert/strict";
import { test } from "node:test";

import { asksWhenTold, isTyped, newestOnly, sameTags } from "../src/library-filter.ts";

const later = (ms) => new Promise((r) => setTimeout(r, ms));

test("a_click_does_not_wait", () => {
  let asked = 0;
  const follow = asksWhenTold(() => asked++);
  follow(isTyped({ collection: "x", unfiled: false }));
  assert.equal(asked, 1, "in the same turn");
  follow(isTyped({ query: "" }));
  assert.equal(asked, 2, "an emptied field is a click");
});

test("typing_asks_once", async () => {
  let asked = 0;
  const follow = asksWhenTold(() => asked++, 30);
  for (const query of ["w", "wi", "win", "wind", "winds"]) follow(isTyped({ query }));
  assert.equal(asked, 0);
  await later(60);
  assert.equal(asked, 1);
  follow(true);
  follow(isTyped({ tag: "t" }));
  await later(60);
  assert.equal(asked, 2, "a click takes the place of the waiting one");
});

test("an_older_answer_does_not_replace_a_newer_one", async () => {
  const answers = [later(30).then(() => "old"), Promise.resolve("new")];
  const taken = [];
  const refresh = newestOnly(() => answers.shift(), (a) => taken.push(a));
  const first = refresh();
  await refresh();
  assert.deepEqual(taken, ["new"]);
  await first;
  assert.deepEqual(taken, ["new"], "the old answer is thrown away");
});

test("who_asked_first_waits_for_the_newest", async () => {
  let shown = "";
  const answers = [Promise.reject(new Error("old")), later(20).then(() => "new")];
  const refresh = newestOnly(() => answers.shift(), (a) => (shown = a));
  const first = refresh();
  void refresh();
  await first;
  assert.equal(shown, "new", "also when its own answer failed");
  await assert.rejects(newestOnly(() => Promise.reject(new Error("x")), () => {})(), /x/);
});

test("tags_left_as_they_were_change_nothing", () => {
  for (const typed of ["wind, solar", " solar ,wind,", "wind, wind, solar"]) assert.equal(sameTags(["wind", "solar"], typed), true, typed);
  for (const typed of ["wind", "wind, solar, sea", "Wind, solar", ""]) assert.equal(sameTags(["wind", "solar"], typed), false, typed);
  assert.equal(sameTags([], " , "), true);
});
