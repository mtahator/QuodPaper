// One word for one thing in what a person reads (the string table).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const texts = [...readFileSync(new URL("../src/i18n.ts", import.meta.url), "utf8").matchAll(/^\s*"([\w.]+)":\s*"((?:[^"\\]|\\.)*)"/gm)].map((m) => ({ key: m[1], text: m[2] }));

test("one_word_for_a_folder", () => {
  assert.ok(texts.length > 800, `read ${texts.length}`);
  assert.deepEqual(texts.filter((x) => /\bcollections?\b/i.test(x.text)).map((x) => x.key), []);
});

test("a_made_text_does_not_say_local_model", () => {
  const made = texts.filter((x) => /made by the local model/i.test(x.text)).map((x) => x.key);
  assert.deepEqual(made, [], "a server may have made it");
});
