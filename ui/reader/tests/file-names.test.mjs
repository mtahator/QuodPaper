import assert from "node:assert/strict";
import { test } from "node:test";

import { beside, fileName } from "../src/shell/file-names.ts";

test("saved files get plain names, and the .bib goes beside the notes", () => {
  assert.equal(fileName("Swirl: flames / PVC?  (2020)"), "Swirl flames PVC 2020");
  assert.equal(fileName("جریان چرخشی"), "جریان چرخشی");
  assert.equal(fileName("***"), "paper");
  assert.equal(beside("C:\\notes\\smith.md", "smith2020.bib"), "C:\\notes\\smith2020.bib");
  assert.equal(beside("/home/a/notes.typ", "k.bib"), "/home/a/k.bib");
});
