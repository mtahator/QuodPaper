// The Library's last change (a removal, a move) is undone once: by the Undo in its toast or by
// Ctrl+Z on the Library, whichever comes first. Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { moved, undoSlot } from "../src/shell/undo-slot.ts";

test("the_last_library_change_is_undone_once", async () => {
  const slot = undoSlot();
  const undone = [];
  assert.equal(slot.has(), false);
  const fromToast = slot.keep(async () => void undone.push("removed"));
  assert.equal(slot.has(), true, "Ctrl+Z on the Library can undo it");
  assert.equal(await slot.run(), true, "Ctrl+Z");
  await fromToast(); // the toast's Undo after Ctrl+Z
  assert.deepEqual(undone, ["removed"], "undone once");
  assert.equal(slot.has(), false);
  assert.equal(await slot.run(), false, "nothing left to undo");
});

test("a newer change takes the place of the one before", async () => {
  const slot = undoSlot();
  const undone = [];
  const first = slot.keep(async () => void undone.push("first"));
  slot.keep(async () => void undone.push("second"));
  await slot.run();
  await first(); // the first toast's Undo is spent: its change is no longer the last
  assert.deepEqual(undone, ["second"]);
});

test("the toast's Undo works when it comes first", async () => {
  const slot = undoSlot();
  const undone = [];
  const fromToast = slot.keep(async () => void undone.push("moved"));
  await fromToast();
  assert.equal(await slot.run(), false);
  assert.deepEqual(undone, ["moved"]);
});

test("a_folder_moved_to_where_it_is_keeps_the_undo_before", async () => {
  const slot = undoSlot();
  const asked = [];
  const go = async (to) => void asked.push(to);
  slot.keep(async () => void asked.push("removal undone"));
  assert.equal(await moved("a", "a", go), null);
  assert.equal(await moved(null, null, go), null, "at the top already");
  assert.deepEqual(asked, [], "nothing is asked of the engine");
  await slot.run();
  assert.deepEqual(asked, ["removal undone"]);
  const back = await moved("a", null, go);
  await back();
  assert.deepEqual(asked, ["removal undone", null, "a"]);
});
