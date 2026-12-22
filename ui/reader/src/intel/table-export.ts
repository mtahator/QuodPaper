// A table as text to copy or save (plan 2026-12-12 C6): CSV, TSV, Markdown, LaTeX booktabs and
// pandas DataFrame code. Merged header cells (`span`) are kept where the format can say so.
// Pure, so every export is tested without the app.

export interface ExportCell {
  text: string;
  value?: number | null;
  /** Columns this cell covers (merged header cells); 1 when missing, 0 for a cell that the one
   *  before it covers (the engine keeps those in the row). */
  span?: number;
}

export interface ExportTable {
  rows: ExportCell[][];
  header_rows: number;
  notes?: string[];
}

export type TableFormat = "csv" | "tsv" | "markdown" | "latex" | "pandas";
export const TABLE_FORMATS: TableFormat[] = ["csv", "tsv", "markdown", "latex", "pandas"];

/** Every row as plain texts, one per column: a merged cell's text in its first column. */
export function flat(t: ExportTable): string[][] {
  return t.rows.map((r) => {
    const out: string[] = [];
    for (const c of r) {
      // Already given by the cell that covers it.
      if (c.span === 0) continue;
      out.push(c.text);
      for (let i = 1; i < (c.span ?? 1); i += 1) out.push("");
    }
    return out;
  });
}

const csvField = (s: string): string => (/[",\r\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s);

/** Column names: the header rows of each column joined, a merged cell over all of its columns. */
export function columnNames(t: ExportTable): string[] {
  const n = Math.max(0, ...flat(t).map((r) => r.length));
  const names: string[][] = Array.from({ length: n }, () => []);
  for (const r of t.rows.slice(0, t.header_rows)) {
    let at = 0;
    for (const c of r) {
      for (let i = 0; i < (c.span ?? 1); i += 1) if (c.text.trim() && at + i < n) names[at + i]?.push(c.text.trim());
      at += c.span ?? 1;
    }
  }
  return names.map((parts, i) => parts.join(" ") || `Column ${i + 1}`);
}

const latexEscape = (s: string): string =>
  s
    .replaceAll("\\", "\\textbackslash{}")
    .replace(/([&%$#_{}])/g, "\\$1")
    .replaceAll("~", "\\textasciitilde{}")
    .replaceAll("^", "\\textasciicircum{}");

const mdEscape = (s: string): string => s.replaceAll("|", "\\|").replace(/\r?\n/g, " ");

const pyString = (s: string): string => JSON.stringify(s);

/** A cell as Python: a number when the cell is only that number, else its text. */
function pyValue(c: string): string {
  const t = c.trim().replace("−", "-");
  if (/^-?\d+(\.\d+)?([eE]-?\d+)?$/.test(t)) return t;
  return t === "" ? "None" : pyString(c);
}

export function exportTable(t: ExportTable, format: TableFormat): string {
  const rows = flat(t);
  const n = Math.max(0, ...rows.map((r) => r.length));
  const body = rows.slice(t.header_rows);
  const notes = t.notes ?? [];
  switch (format) {
    case "csv":
      return rows.map((r) => r.map(csvField).join(",")).join("\r\n");
    case "tsv":
      return rows.map((r) => r.map((c) => c.replace(/[\t\r\n]+/g, " ")).join("\t")).join("\n");
    case "markdown": {
      const head = columnNames(t);
      const line = (r: string[]): string => `| ${r.map(mdEscape).join(" | ")} |`;
      const out = [line(head), `|${head.map((_, i) => (i === 0 ? " --- " : " ---: ")).join("|")}|`, ...body.map(line)];
      return [...out, ...notes.map((x) => `\n${mdEscape(x)}`)].join("\n");
    }
    case "latex": {
      const spec = `l${"r".repeat(Math.max(0, n - 1))}`;
      const headLines = t.rows.slice(0, t.header_rows).map((r) => `${r.filter((c) => c.span !== 0).map((c) => ((c.span ?? 1) > 1 ? `\\multicolumn{${c.span}}{c}{${latexEscape(c.text)}}` : latexEscape(c.text))).join(" & ")} \\\\`);
      const lines = [
        `\\begin{tabular}{${spec}}`,
        "\\toprule",
        ...headLines,
        ...(t.header_rows > 0 ? ["\\midrule"] : []),
        ...body.map((r) => `${r.map(latexEscape).join(" & ")} \\\\`),
        "\\bottomrule",
        "\\end{tabular}",
      ];
      if (notes.length > 0) lines.push(...notes.map((x) => `% ${x.replace(/\r?\n/g, " ")}`));
      return lines.join("\n");
    }
    case "pandas": {
      const multi = t.header_rows > 1 && t.rows.slice(0, t.header_rows).some((r) => r.some((c) => (c.span ?? 1) > 1));
      const cols = multi
        ? `pd.MultiIndex.from_tuples([${headerTuples(t).map((x) => `(${x.map(pyString).join(", ")})`).join(", ")}])`
        : `[${columnNames(t).map(pyString).join(", ")}]`;
      const data = body.map((r) => `        [${Array.from({ length: n }, (_, i) => pyValue(r[i] ?? "")).join(", ")}],`);
      return ["import pandas as pd", "", "df = pd.DataFrame(", "    [", ...data, "    ],", `    columns=${cols},`, ")", ""].join("\n");
    }
  }
}

/** For each column, the header of each header row (a merged cell's text under all its columns). */
export function headerTuples(t: ExportTable): string[][] {
  const n = Math.max(0, ...flat(t).map((r) => r.length));
  const out: string[][] = Array.from({ length: n }, () => []);
  for (const r of t.rows.slice(0, t.header_rows)) {
    let at = 0;
    for (const c of r) {
      for (let i = 0; i < (c.span ?? 1); i += 1) out[at + i]?.push(c.text.trim());
      at += c.span ?? 1;
    }
  }
  return out;
}

/** File name extension of a format. */
export const EXTENSION: Record<TableFormat, string> = { csv: "csv", tsv: "tsv", markdown: "md", latex: "tex", pandas: "py" };
