import assert from "node:assert/strict";
import { test } from "node:test";

import { columnNames, exportTable, headerTuples } from "../src/intel/table-export.ts";

const c = (text, span) => (span ? { text, span } : { text });
// A regression table with a merged header over two models and a note.
const table = {
  header_rows: 2,
  rows: [
    [c(""), c("Wage, log", 2)],
    [c("Variable"), c("(1)"), c("(2)")],
    [c("Education"), c("0.081***"), c("0.064***")],
    [c(""), c("(0.004)"), c("(0.005)")],
    [c("R&D share_%"), c("−1.5"), c("2")],
  ],
  notes: ["Standard errors in parentheses. *** p<0.01"],
};

test("column names join the header rows; a merged cell names all its columns", () => {
  assert.deepEqual(columnNames(table), ["Variable", "Wage, log (1)", "Wage, log (2)"]);
  assert.deepEqual(headerTuples(table), [["", "Variable"], ["Wage, log", "(1)"], ["Wage, log", "(2)"]]);
});

test("CSV and TSV keep every cell in its column", () => {
  assert.equal(exportTable(table, "csv").split("\r\n")[0], ',"Wage, log",');
  assert.equal(exportTable(table, "tsv").split("\n")[3], "\t(0.004)\t(0.005)");
});

test("Markdown has one header line and right-aligned numbers", () => {
  const md = exportTable(table, "markdown").split("\n");
  assert.equal(md[0], "| Variable | Wage, log (1) | Wage, log (2) |");
  assert.equal(md[1], "| --- | ---: | ---: |");
  assert.equal(md[4], "| R&D share_% | −1.5 | 2 |");
});

test("LaTeX uses booktabs, a multicolumn header and escapes", () => {
  const tex = exportTable(table, "latex");
  assert.ok(tex.startsWith("\\begin{tabular}{lrr}\n\\toprule\n & \\multicolumn{2}{c}{Wage, log} \\\\\nVariable & (1) & (2) \\\\\n\\midrule"));
  assert.ok(tex.includes("R\\&D share\\_\\% & −1.5 & 2 \\\\"));
  assert.ok(tex.includes("\\bottomrule\n\\end{tabular}\n% Standard errors"));
});

test("pandas code builds the same table, numbers as numbers", () => {
  const py = exportTable(table, "pandas");
  assert.ok(py.includes('pd.MultiIndex.from_tuples([("", "Variable"), ("Wage, log", "(1)"), ("Wage, log", "(2)")])'));
  assert.ok(py.includes('        ["R&D share_%", -1.5, 2],'));
  assert.ok(py.includes('        ["Education", "0.081***", "0.064***"],'));
});
