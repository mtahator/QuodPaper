// The steps the chat shows while it answers. Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { addStep } from "../src/assistant/steps.ts";

const plain = (step) => `(${step})`;

test("each new thing done is a line, and the growing answer adds none", () => {
  let steps = [plain("planning")];
  let before = "planning";
  const on = (step, detail) => {
    steps = addStep(steps, before, { step, detail }, plain);
    before = step;
  };
  on("planning", "Looking in Table 1 (page 14)");
  on("planning");
  on("reading", "Using 8 of 28 rows of Table 1");
  on("answering", "Writing the answer from 7 passages");
  on("answering");
  on("answering", null);
  on("checking", "Checking every number against Table 1");
  on("done");
  assert.deepEqual(steps.slice(1), [
    "Looking in Table 1 (page 14)",
    "Using 8 of 28 rows of Table 1",
    "Writing the answer from 7 passages",
    "Checking every number against Table 1",
  ]);
});

test("a step without words has the usual ones, and the same line is not said twice", () => {
  assert.deepEqual(addStep(["Searching"], "searching", { step: "web" }, plain), ["Searching", "(web)"]);
  assert.deepEqual(addStep(["a", "b"], "reading", { step: "reading", detail: "a" }, plain), ["a", "b"]);
});
