import assert from "node:assert/strict";
import { test } from "node:test";

import { cellKey, matrixTable } from "../src/intel/matrix.ts";
import { exportTable } from "../src/intel/table-export.ts";

test("the matrix exports as CSV and Markdown, with Not stated and pages", () => {
  const papers = [
    { id: "a", title: "Wood, carbon" },
    { id: "b", title: "Steel" },
  ];
  const cells = new Map([
    [cellKey("a", 0), { status: "stated", value: "ImageNet", quote: "We use ImageNet.", page: 4 }],
    [cellKey("a", 1), { status: "not_stated" }],
    [cellKey("b", 0), { status: "stated", value: "CIFAR-10 | 100", page: null }],
  ]);
  const t = matrixTable(papers, ["Datasets", "Metrics"], cells, { paper: "Paper", notStated: "Not stated", page: (n) => `p. ${n}` });
  assert.equal(exportTable(t, "csv"), 'Paper,Datasets,Metrics\r\n"Wood, carbon",ImageNet (p. 4),Not stated\r\nSteel,CIFAR-10 | 100,');
  const md = exportTable(t, "markdown").split("\n");
  assert.equal(md[0], "| Paper | Datasets | Metrics |");
  assert.equal(md[3], "| Steel | CIFAR-10 \\| 100 |  |");
});
