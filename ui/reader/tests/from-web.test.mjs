// "From the web": a DOI in any of its spellings is told from a web address, and every failure has
// its words. Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { given, whyOf } from "../src/shell/from-web.ts";

test("a_doi_is_told_from_a_web_address", () => {
  for (const text of ["10.1371/journal.pone.0000308", " doi:10.1371/journal.pone.0000308 ", "DOI: 10.1371/journal.pone.0000308", "https://doi.org/10.1371/journal.pone.0000308", "http://dx.doi.org/10.1371/journal.pone.0000308", "doi.org/10.1371/journal.pone.0000308", "https://doi.org/10.1371%2Fjournal.pone.0000308"])
    assert.deepEqual(given(text), { doi: "10.1371/journal.pone.0000308" }, text);
  assert.deepEqual(given("https://arxiv.org/abs/1706.03762"), { url: "https://arxiv.org/abs/1706.03762" });
  assert.deepEqual(given("arxiv.org/abs/1706.03762"), { url: "https://arxiv.org/abs/1706.03762" });
  assert.deepEqual(given("https://link.springer.com/article/10.1007/s1"), { url: "https://link.springer.com/article/10.1007/s1" });
  assert.deepEqual(given("https://doi.org/%E0%A4%A"), { url: "https://doi.org/%E0%A4%A" });
  assert.deepEqual(given("a paper"), { url: "a paper" });
});

test("every_failed_download_has_its_words", () => {
  assert.equal(whyOf({ kind: "not_pdf", message: "…" }), "not_pdf");
  assert.equal(whyOf({ error: { code: "failed", kind: "unknown_work" } }), "unknown_work");
  assert.equal(whyOf({ kind: "failed", message: "curl is needed" }), null);
  assert.equal(whyOf(new Error("x")), null);
  const read = (f) => readFileSync(new URL(f, import.meta.url), "utf8");
  const strings = read("../../kit/src/i18n.ts");
  const kinds = [...read("../src/shell/from-web.ts").match(/KINDS = \[(.*?)\]/s)[1].matchAll(/"(\w+)"/g)].map((m) => m[1]);
  // What the host answers with is among them (`failed` keeps its own message).
  const host = read("../../../hosts/reader/src-tauri/src/shell.rs");
  const said = [...host.matchAll(/=> "(\w+)",/g)].map((m) => m[1]).filter((k) => k !== "failed");
  assert.ok(said.length >= 4 && said.every((k) => kinds.includes(k)), said.join());
  for (const k of kinds) assert.ok(strings.includes(`"web.why.${k}"`), k);
});
