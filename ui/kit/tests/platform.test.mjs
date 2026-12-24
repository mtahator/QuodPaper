// The keys and words of a Mac (docs/design/macos-2026-12-24.md §5).
import assert from "node:assert/strict";
import { test } from "node:test";

import { caretKey, chord, primary } from "../src/keymap.ts";
import { keyParts, keysHere, shortcut, wording } from "../src/platform.ts";

const key = (k, mods = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });

test("shortcuts_are_written_the_way_of_each_system", () => {
  assert.equal(shortcut("Ctrl+Shift+O", false), "Ctrl+Shift+O");
  assert.equal(shortcut("Ctrl+Shift+O", true), "⇧⌘O");
  assert.equal(shortcut("Alt+←", true), "⌥←");
  assert.equal(shortcut("Esc", true), "Esc");
  assert.equal(shortcut("Ctrl+Tab", true), "⌃Tab");
  assert.deepEqual(keyParts("Ctrl+Shift+M", true), ["⇧", "⌘", "M"]);
  assert.deepEqual(keyParts("Ctrl+Shift+M", false), ["Ctrl", "Shift", "M"]);
});

test("a key that macOS keeps has another one", () => {
  assert.equal(keysHere("Ctrl+H", true), "Ctrl+Shift+H");
  assert.equal(shortcut("Ctrl+H", true), "⇧⌘H");
  assert.equal(keysHere("Ctrl+H", false), "Ctrl+H");
});

test("Cmd is the shortcut key on a Mac, and Ctrl is not", () => {
  assert.equal(chord(key("o", { metaKey: true, shiftKey: true }), true), chord("Ctrl+Shift+O"));
  assert.notEqual(chord(key("e", { ctrlKey: true }), true), chord("Ctrl+E"));
  assert.equal(chord(key("a", { ctrlKey: true }), true), chord("control+a"));
  assert.equal(shortcut("Control+A", true), "⌃A");
  assert.equal(primary(key("a", { ctrlKey: true }), true), false);
  assert.equal(chord(key("Tab", { ctrlKey: true }), true), chord("Ctrl+Tab"));
  assert.equal(chord(key("e", { ctrlKey: true }), false), chord("Ctrl+E"));
});

test("Home and End move the caret on a Mac, where they would scroll the page", () => {
  assert.deepEqual(caretKey(key("Home"), true), ["move", "backward"]);
  assert.deepEqual(caretKey(key("End", { shiftKey: true }), true), ["extend", "forward"]);
  assert.equal(caretKey(key("End", { metaKey: true }), true), null);
  assert.equal(caretKey(key("a"), true), null);
  assert.equal(caretKey(key("Home"), false), null);
});

test("texts name this system's keys, and a Mac has no graphics card", () => {
  assert.equal(wording("Ctrl+Enter to send · Enter for a new line", true), "⌘Enter to send · Enter for a new line");
  assert.equal(wording("Find a command: table, formula, task, Ctrl+J…", true), "Find a command: table, formula, task, ⌘J…");
  assert.equal(wording("Tab keeps · Ctrl+→ one word · Esc drops", true), "Tab keeps · ⌘→ one word · Esc drops");
  assert.equal(wording("No graphics card that the model can use", true), "No GPU that the model can use");
  assert.equal(wording("Ctrl+Enter", false), "Ctrl+Enter");
});
