import assert from "node:assert/strict";
import { test } from "node:test";

import { attachmentFor, namedBy, parseDelimited, sheetView } from "../src/intel/sheet.ts";

test("CSV with quotes, doubled quotes and line breaks; TSV; a byte-order mark", () => {
  assert.deepEqual(parseDelimited('\uFEFFgene,note\r\nBRCA1,"a, b"\r\nTP53,"say ""hi""\nthere"\r\n', ","), [
    ["gene", "note"],
    ["BRCA1", "a, b"],
    ["TP53", 'say "hi"\nthere'],
  ]);
  assert.deepEqual(parseDelimited("a\tb\n1\t2", "\t"), [["a", "b"], ["1", "2"]]);
});

test("search, a filter per column and a sort by numbers", () => {
  const body = [
    ["BRCA1", "breast", "0.9"],
    ["TP53", "many", "1,200"],
    ["EGFR", "lung", "-0.5"],
    ["KRAS", "lung", "n/a"],
  ];
  assert.deepEqual(sheetView(body, { search: "lung" }), [2, 3]);
  assert.deepEqual(sheetView(body, { filters: { 0: "r" } }), [0, 2, 3]);
  assert.deepEqual(sheetView(body, { sort: { col: 2, dir: 1 } }), [2, 0, 1, 3]);
  assert.deepEqual(sheetView(body, { sort: { col: 2, dir: -1 } }), [1, 0, 2, 3]);
});

test("200 000 rows are filtered and sorted quickly", () => {
  const body = Array.from({ length: 200_000 }, (_, i) => [`g${i}`, String((i * 7919) % 1000)]);
  const t0 = performance.now();
  const kept = sheetView(body, { filters: { 0: "9" }, sort: { col: 1, dir: 1 } });
  assert.ok(kept.length > 1000);
  assert.ok(performance.now() - t0 < 2000, "under two seconds");
});

test("a mention names an attached sheet, or a label in the SI PDF", () => {
  const files = [
    { name: "Supplementary_Data_1.csv", kind: "csv" },
    { name: "Table S2.txt", kind: "tsv" },
    { name: "Supplementary Information.pdf", kind: "pdf" },
  ];
  assert.deepEqual(namedBy("Suppl. Fig. 7"), { kind: "figure", number: "7" });
  assert.equal(attachmentFor("Supplementary Data 1", files)?.file.name, "Supplementary_Data_1.csv");
  assert.equal(attachmentFor("Table S2", files)?.file.name, "Table S2.txt");
  assert.deepEqual(attachmentFor("Figure S7", files), { file: files[2], label: "Figure S7" });
  assert.equal(attachmentFor("Supplementary Data 4", files), null);
  assert.equal(attachmentFor("Table S2", []), null);
});

test("an SI figure or table is found by its label", async () => {
  const { findLabelled } = await import("../src/intel/sheet.ts");
  const objects = [{ label: "Fig. S6", page: 3 }, { label: "Fig. S7.", page: 4 }, { label: "Table S2", page: 9 }];
  assert.equal(findLabelled(objects, "Figure S7")?.page, 4);
  assert.equal(findLabelled(objects, "Table S2")?.page, 9);
  assert.equal(findLabelled(objects, "Table S3"), null);
});
