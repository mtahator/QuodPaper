// The Cite sheet's helpers (plan C1). Run with `pnpm --filter @electropaper/reader-ui test`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { FORMATS, STYLES, fileName, itemOfWork, runs } from "../src/references/cite.ts";

test("an entry's italics and bold are runs of text, and its escapes are undone", () => {
  assert.deepEqual(runs("Smith, J. (2021). T &amp; U. <i>Journal &lt;X&gt;</i>, <b>2021</b>"), [
    { text: "Smith, J. (2021). T & U. ", italic: false, bold: false },
    { text: "Journal <X>", italic: true, bold: false },
    { text: ", ", italic: false, bold: false },
    { text: "2021", italic: false, bold: true },
  ]);
  // Anything that is not <i> or <b> stays text.
  assert.deepEqual(runs("&lt;script&gt;"), [{ text: "<script>", italic: false, bold: false }]);
});

test("seven styles and four formats; a matched work keeps the entry as printed", () => {
  assert.equal(STYLES.length, 7);
  assert.equal(FORMATS.length, 4);
  const item = itemOfWork({ title: "T", authors: ["A B"], venue: "V", year: 2020, ids: { doi: "10.1/x" }, links: { page: "https://p" } }, "printed");
  assert.equal(item.year, "2020");
  assert.equal(item.container, "V");
  assert.equal(item.url, null);
  assert.equal(item.text, "printed");
});

test("a file is named by the title's first words", () => {
  assert.equal(fileName("Fast lithium: transport in thin films and more words", "bib"), "Fast-lithium-transport-in-thin-films.bib");
  assert.equal(fileName("  ", "ris"), "references.ris");
});
