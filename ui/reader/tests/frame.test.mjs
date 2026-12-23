import assert from "node:assert/strict";
import { test } from "node:test";

// The frame reads the window's size and what it kept in browser storage.
const kept = new Map([["ep.right", '"assistant"'], ["ep.left", "null"]]);
globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) };
globalThis.window = { innerWidth: 1280, addEventListener() {}, localStorage: globalThis.localStorage };
const { leftPanel, rightPanel, setLeftPanel, toggleRightPanel } = await import("../src/shell/frame.ts");

test("a_chat_left_open_opens_again", () => {
  assert.equal(rightPanel(), "assistant");
});

test("notes_and_chat_take_each_others_place", () => {
  toggleRightPanel("notes");
  assert.equal(rightPanel(), "notes", "from the chat, Notes brings the notes (it does not close the panel)");
  toggleRightPanel("assistant");
  assert.equal(rightPanel(), "assistant");
  assert.equal(kept.get("ep.right"), '"assistant"', "kept for the next start");
  toggleRightPanel("assistant");
  assert.equal(rightPanel(), null);
});

test("a_narrow_window_gives_the_chat_the_side_panels_place", () => {
  globalThis.window.innerWidth = 800;
  setLeftPanel("outline");
  toggleRightPanel("assistant");
  assert.equal(rightPanel(), "assistant");
  assert.equal(leftPanel(), null);
});
