// The order in which the pages are drawn (viewer/queue.ts).
import assert from "node:assert/strict";
import { test } from "node:test";

import { afterDrawing, enqueue } from "../src/viewer/queue.ts";

const turn = () => new Promise((r) => setTimeout(r, 0));

/** A drawing that ends when told. */
function drawing(name, priority, log) {
  let end;
  const cancel = enqueue({ priority: () => priority, run: () => (log.push(name), new Promise((r) => (end = r))) });
  return { cancel, end: () => end() };
}

test("the page in view is drawn before its neighbours and before its words are asked for", async () => {
  const log = [];
  const beside = drawing("beside", 900, log);
  const view = drawing("view", 0, log);
  afterDrawing(() => log.push("words"));
  await turn();
  assert.deepEqual(log, ["view"]);
  view.end();
  await turn();
  assert.deepEqual([...log].sort(), ["beside", "view", "words"]);
  beside.end();
  await turn();
});

test("words do not wait when nothing is drawn, nor for a page that is gone", async () => {
  const log = [];
  afterDrawing(() => log.push("at once"));
  await turn();
  const gone = drawing("gone", 0, log);
  gone.cancel();
  afterDrawing(() => log.push("after"));
  await turn();
  assert.deepEqual(log, ["at once", "after"]);
});
