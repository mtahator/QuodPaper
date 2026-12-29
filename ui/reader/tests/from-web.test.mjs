// "From the web": a DOI in any of its spellings is told from a web address, and every failure has
// its words. Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { doiIn, given, whyOf } from "../src/shell/from-web.ts";

test("every_way_to_write_an_arxiv_number", () => {
  const paper = (id, version, address) => ({ doi: `10.48550/arXiv.${id}`, arxiv: { pdf: `https://arxiv.org/pdf/${id}${version}`, address } });
  for (const text of ["arXiv:1706.03762", "arxiv: 1706.03762", " 1706.03762 "]) assert.deepEqual(given(text), paper("1706.03762", "", false), text);
  assert.deepEqual(given("1706.03762v5"), paper("1706.03762", "v5", false));
  for (const text of ["arXiv:1706.03762v5 [cs.CL]", "1706.03762v5 [cs.CL]", "arXiv:1706.03762v5 [cs.CL] 6 Dec 2017", "arXiv:1706.03762v5  [cond-mat.mes-hall]"])
    assert.deepEqual(given(text), paper("1706.03762", "v5", false), text);
  assert.deepEqual(given("hep-th/9901001"), paper("hep-th/9901001", "", false));
  assert.deepEqual(given("arXiv:math.GT/0309136"), paper("math.GT/0309136", "", false));
  for (const text of ["https://arxiv.org/abs/1706.03762", "arxiv.org/abs/1706.03762", "https://arxiv.org/pdf/1706.03762", "http://www.arxiv.org/pdf/1706.03762.pdf", "https://export.arxiv.org/abs/1706.03762?context=cs", "https://arxiv.org/html/1706.03762"])
    assert.deepEqual(given(text), paper("1706.03762", "", true), text);
  assert.deepEqual(given("https://arxiv.org/pdf/1706.03762v5.pdf"), paper("1706.03762", "v5", true));
  assert.deepEqual(given("https://arxiv.org/abs/hep-th/9901001"), paper("hep-th/9901001", "", true));
});

test("a_number_that_is_none_is_refused", () => {
  for (const text of ["1706", "12345.6", "1799.03762"]) assert.deepEqual(given(text), { url: text }, "the host says it is no address");
  assert.deepEqual(given("https://arxiv.org/list/cs.CL/recent"), { url: "https://arxiv.org/list/cs.CL/recent" });
});

test("a_doi_is_told_from_a_web_address", () => {
  for (const text of ["10.1371/journal.pone.0000308", " doi:10.1371/journal.pone.0000308 ", "DOI: 10.1371/journal.pone.0000308", "https://doi.org/10.1371/journal.pone.0000308", "http://dx.doi.org/10.1371/journal.pone.0000308", "doi.org/10.1371/journal.pone.0000308", "https://doi.org/10.1371%2Fjournal.pone.0000308"])
    assert.deepEqual(given(text), { doi: "10.1371/journal.pone.0000308" }, text);
  assert.deepEqual(given("https://link.springer.com/article/10.1007/s1"), { url: "https://link.springer.com/article/10.1007/s1" });
  assert.deepEqual(given("https://doi.org/%E0%A4%A"), { url: "https://doi.org/%E0%A4%A" });
  assert.deepEqual(given("a paper"), { url: "a paper" });
});

test("the_doi_in_a_publisher_s_address_is_found", () => {
  for (const url of ["https://a.example/doi/pdf/10.1000/abc.1", "https://a.example/doi/10.1000/abc.1/full?x=1#y", "https://a.example/file?id=10.1000/abc.1&type=printable", "https://a.example/doi/10.1000%2Fabc.1", "https://a.example/content/10.1000/abc.1.full.pdf"])
    assert.equal(doiIn(url), "10.1000/abc.1", url);
  for (const url of ["https://a.example/articles/s1-020.pdf", "https://a.example/v10.1/file.pdf"]) assert.equal(doiIn(url), null, url);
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
