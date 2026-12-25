import assert from "node:assert/strict";
import { test } from "node:test";

import { fieldEdit } from "../src/shell/field-undo.ts";

const press = (key, more = {}) => ({ key, ctrlKey: true, altKey: false, metaKey: false, shiftKey: false, ...more });

test("undo and redo of a text field", () => {
  assert.equal(fieldEdit(press("z"), "INPUT"), "undo");
  assert.equal(fieldEdit(press("Z", { shiftKey: true }), "TEXTAREA"), "redo");
  assert.equal(fieldEdit(press("y"), "INPUT"), "redo");
});

test("other keys and places are left alone", () => {
  assert.equal(fieldEdit(press("z"), "DIV"), null);
  assert.equal(fieldEdit(press("z"), undefined), null);
  assert.equal(fieldEdit(press("z", { ctrlKey: false }), "INPUT"), null);
  assert.equal(fieldEdit(press("z", { altKey: true }), "INPUT"), null);
  assert.equal(fieldEdit(press("c"), "INPUT"), null);
});
