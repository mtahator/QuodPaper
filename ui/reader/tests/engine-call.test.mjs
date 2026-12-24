// The life of a call to the engine. Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { createCall, failureOf, needsModel } from "../src/shell/engine-call.ts";

const gate = () => {
  let done, fail;
  const promise = new Promise((a, b) => ((done = a), (fail = b)));
  return { promise, done, fail };
};
const failed = (code, kind) => Object.assign(new Error("it failed"), { error: { code, kind } });

test("an answer is given to the newest call only, and the one before is cancelled", async () => {
  const cancelled = [];
  const call = createCall((id) => cancelled.push(id));
  const a = gate();
  const b = gate();
  let first;
  const one = call.run((id) => ((first = id), a.promise));
  const two = call.run(() => b.promise);
  assert.deepEqual(cancelled, [first]);
  a.done("old");
  assert.equal(await one, null);
  assert.ok(call.busy());
  b.done("new");
  assert.deepEqual(await two, { ok: true, value: "new" });
  assert.ok(!call.busy());
});

test("stop leaves the call; cancel still waits for what the engine says", async () => {
  const cancelled = [];
  const call = createCall((id) => cancelled.push(id));
  const a = gate();
  const left = call.run(() => a.promise);
  call.stop();
  assert.ok(!call.busy());
  a.done("late");
  assert.equal(await left, null);

  const b = gate();
  const waited = call.run(() => b.promise);
  call.cancel();
  assert.ok(call.busy());
  b.fail(failed("cancelled"));
  assert.equal((await waited).failure.kind, "cancelled");
  assert.equal(call.error(), null, "a cancelled call did not fail");
  assert.equal(cancelled.length, 2);
});

test("streamed parts of another call are dropped, and a failure is kept", async () => {
  const call = createCall(() => {});
  const a = gate();
  let id;
  const run = call.run((i) => ((id = i), a.promise), "");
  call.stream("other", () => "no");
  call.stream(id, (t) => `${t}He`);
  call.stream(id, (t) => `${t}llo`);
  assert.equal(call.partial(), "Hello");
  a.fail(failed("failed", "no_model"));
  assert.equal((await run).ok, false);
  assert.equal(call.partial(), null);
  assert.equal(call.error().kind, "no_model");
  assert.ok(needsModel(call.error().kind));
  assert.equal(failureOf("plain").kind, "");
  assert.equal(failureOf(failed("needs_approval")).kind, "needs_approval");
});
