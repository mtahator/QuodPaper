// Every command the window calls by name is one the app lets it call: a missing one works in the
// engines' tests and does nothing in the app.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const src = new URL("../src/", import.meta.url);
const allowed = readFileSync(new URL("../../../hosts/reader/src-tauri/allowed-commands.json", import.meta.url), "utf8");

test("the app allows every command the window calls", () => {
  const files = readdirSync(src, { recursive: true }).filter((f) => /\.tsx?$/.test(f));
  const called = new Set();
  for (const f of files) {
    const text = readFileSync(new URL(f.replaceAll("\\", "/"), src), "utf8");
    for (const m of text.matchAll(/\bbus(?:<[^>(]*>)?\(\s*"([a-z_]+\.[a-z_]+)"/g)) called.add(m[1]);
  }
  assert.ok(called.size > 50, `only ${called.size} calls were found`);
  assert.deepEqual([...called].filter((c) => !allowed.includes(`"${c}"`)).sort(), []);
});
