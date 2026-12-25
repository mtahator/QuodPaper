// The keys of the Library, and that none of them reaches it behind a dialog (problem 39).
import assert from "node:assert/strict";
import { test } from "node:test";

import { dialogOpen, openDialog, topDialog } from "../../kit/src/dialogs.ts";
import { libraryKey } from "../src/shell/library-keys.ts";

const press = (key, primary = false, now = {}) => libraryKey({ key, primary }, { covered: dialogOpen(), dragging: false, chosen: 2, ...now });

test("the_keys_of_the_library", () => {
  assert.equal(press("Delete"), "remove");
  assert.equal(press("a", true), "all");
  assert.equal(press("Escape"), "clear");
  assert.equal(press("Escape", false, { dragging: true }), "stop_drag");
  assert.equal(press("Delete", false, { chosen: 0 }), null);
  assert.equal(press("a"), null, "an a without Ctrl is only a letter");
});

test("no_key_reaches_the_library_behind_a_dialog", () => {
  const [settings, shortcuts] = [{}, {}];
  const none = () => [press("Delete"), press("a", true), press("Escape"), press("Escape", false, { dragging: true })].every((k) => k === null);
  const closeSettings = openDialog(settings);
  const closeShortcuts = openDialog(shortcuts);
  assert.equal(topDialog(), shortcuts);
  assert.ok(none());
  closeShortcuts();
  assert.equal(topDialog(), settings);
  assert.ok(none(), "one is still open");
  closeSettings();
  closeSettings();
  assert.equal(press("Delete"), "remove", "closed: the keys are back");
});
