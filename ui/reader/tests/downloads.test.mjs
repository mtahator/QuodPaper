// Model downloads: one at a time, each can be stopped, gone on with and thrown away
// (docs/design/first-run-setup.md). Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { STOPPED, createQueue, ggufName, isIn, percent } from "../src/downloads/queue.ts";

/** A queue with a stand-in host: a running download ends when it is told to. */
function setup() {
  const ends = new Map();
  const log = [];
  let list = [];
  const q = createQueue({
    stop: async (id) => {
      log.push(`stop ${id}`);
      ends.get(id).no(STOPPED);
    },
    discard: async (id) => void log.push(`discard ${id}`),
    changed: (l) => (list = l),
  });
  const spec = (id) => ({ id, label: id.toUpperCase(), total: 100, run: () => new Promise((yes, no) => (log.push(`run ${id}`), ends.set(id, { yes, no }))) });
  const states = () => Object.fromEntries(list.map((d) => [d.id, d.state]));
  return { q, spec, ends, log, states, list: () => list };
}

test("a_running_download_can_be_stopped_and_gone_on_with", async () => {
  const { q, spec, ends, log, states, list } = setup();
  const first = q.add(spec("a"));
  q.progress("a", 40, 100);
  await q.stop("a");
  assert.equal(await first, false);
  assert.deepEqual(states(), { a: "stopped" });
  assert.equal(list()[0].received, 40, "what is here is kept");
  const again = q.resume("a");
  assert.deepEqual(states(), { a: "running" });
  assert.equal(list()[0].received, 40);
  ends.get("a").yes();
  assert.equal(await again, true);
  assert.deepEqual(states(), { a: "done" });
  assert.deepEqual(log, ["run a", "stop a", "run a"]);
});

test("stopping_one_lets_the_next_begin", async () => {
  const { q, spec, states, log } = setup();
  const a = q.add(spec("a"));
  void q.add(spec("b"));
  const c = q.add(spec("c"));
  assert.deepEqual(states(), { a: "running", b: "waiting", c: "waiting" });
  await q.stop("c");
  assert.equal(await c, false);
  await q.stop("a");
  await a;
  assert.deepEqual(states(), { a: "stopped", b: "running", c: "stopped" });
  assert.deepEqual(log, ["run a", "stop a", "run b"], "one that waited never began");
});

test("deleting_a_download_stops_it_first", async () => {
  const { q, spec, log, list } = setup();
  void q.add(spec("a"));
  await q.discard("a");
  assert.deepEqual(log, ["run a", "stop a", "discard a"]);
  assert.deepEqual(list(), []);
});

test("a_failure_says_why_and_can_be_tried_again", async () => {
  const { q, spec, ends, states, list } = setup();
  const a = q.add(spec("a"));
  ends.get("a").no("no network");
  assert.equal(await a, false);
  assert.equal(list()[0].error, "no network");
  void q.resume("a");
  assert.deepEqual(states(), { a: "running" });
  assert.equal(list()[0].error, undefined);
});

test("asked_twice_it_runs_once", async () => {
  const { q, spec, ends, log } = setup();
  const both = [q.add(spec("a")), q.add(spec("a"))];
  ends.get("a").yes();
  assert.deepEqual(await Promise.all(both), [true, true]);
  assert.deepEqual(log, ["run a"]);
});

test("what_an_earlier_run_left_is_offered_and_never_begins_by_itself", async () => {
  const { q, spec, states, log, list } = setup();
  void q.add(spec("a"));
  q.found([{ ...spec("a"), received: 1 }, { ...spec("b"), received: 30 }]);
  assert.deepEqual(states(), { a: "running", b: "stopped" });
  assert.equal(percent(list()[1]), 30);
  assert.deepEqual(log, ["run a"]);
});

test("a_link_gives_the_name_the_host_gives", () => {
  assert.equal(ggufName("https://huggingface.co/x/y/resolve/main/M-Q4_K_M.gguf?download=true"), "M-Q4_K_M.gguf");
  assert.equal(ggufName("https://example.org/a%20b.gguf"), "a20b.gguf");
  for (const bad of ["http://example.org/m.gguf", "https://example.org/m.bin", "https://m.gguf", "https://example.org/.gguf"]) assert.equal(ggufName(bad), null, bad);
});

test("only_models_of_the_app_s_own_folder_can_be_deleted", () => {
  const own = "C:\\Users\\me\\AppData\\models\\llm";
  assert.ok(isIn("C:\\Users\\me\\AppData\\models/llm\\m.gguf", own));
  assert.ok(!isIn("C:\\Users\\me\\AppData\\models\\llm\\deep\\m.gguf", own));
  assert.ok(!isIn("D:\\models\\m.gguf", own));
  assert.ok(!isIn("D:\\models\\m.gguf", ""));
});
