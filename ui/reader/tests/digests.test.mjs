// A summary that was made is read once, for everyone who shows it.
import assert from "node:assert/strict";
import { test } from "node:test";

import { digestStore } from "../src/assistant/digests.ts";

const later = (ms) => new Promise((r) => setTimeout(r, ms));
/** What was started is over: in turns, so that a busy computer changes nothing. */
const settled = async () => {
  for (let i = 0; i < 6; i += 1) await later(10);
};
const digest = (paper, more = {}) => ({ paper, level: "full", complete: true, made_ms: 5, sections: [], objects: [], pages: 1, title: paper, version: 1, ...more });

function store(there = {}) {
  const calls = [];
  const s = digestStore({
    all: async () => (calls.push("knowledge.digests"), Object.values(there).map((d) => ({ paper: d.paper, level: d.level, ready: false, made_ms: d.made_ms }))),
    one: async (p) => (calls.push("knowledge.get_digest"), await later(5), there[p] ?? null),
  });
  return { s, calls, there };
}

test("a_finished_part_reads_one_summary", async () => {
  const { s, calls, there } = store({ a: digest("a", { level: "basic", made_ms: 1 }) });
  // The list, the brain mark, the Ask view, and the open summary.
  await Promise.all([s.load(), s.load(), s.load()]);
  let shown = null;
  const stop = s.watch("a", (d) => (shown = d), assert.fail);
  await settled();
  assert.deepEqual(calls.splice(0), ["knowledge.digests", "knowledge.get_digest"], "the start: each once");

  there.a = digest("a", { summary: "Wind." });
  s.made("a");
  await settled();
  assert.deepEqual(calls, ["knowledge.get_digest"], "one event, one summary, no list");
  assert.equal(shown.summary, "Wind.");
  assert.ok(s.infos().get("a").ready);
  stop();
});

test("a_part_made_while_reading_is_not_lost", async () => {
  const { s, calls, there } = store({ a: digest("a", { complete: false }) });
  s.made("a");
  s.made("a");
  there.a = digest("a");
  s.made("a");
  await settled();
  assert.equal(calls.length, 2, "one more look, not one for each");
  assert.ok(s.infos().get("a").ready);
});

test("an_older_list_does_not_hide_a_newer_summary", async () => {
  const { s, there } = store({ a: digest("a", { level: "basic", made_ms: 1 }) });
  s.made("a");
  await settled();
  there.a = digest("a", { level: "basic", made_ms: 0 });
  await s.load(true);
  assert.equal(s.infos().get("a").made_ms, 1);
});
