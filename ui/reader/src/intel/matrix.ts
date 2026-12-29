// The cross-paper matrix (plan 2026-12-12 C9): rows are papers, columns are questions; cells come
// from `knowledge.matrix_cell`. Pure: the column names and the table to export.

import type { ExportTable } from "./table-export";

export type MatrixKind = "datasets" | "metrics" | "baselines" | "hyperparameters" | "population" | "intervention" | "comparison" | "outcome" | "custom";

export interface Column {
  kind: MatrixKind;
  question?: string;
}

export interface Cell {
  status: "stated" | "unproven" | "not_stated";
  value?: string | null;
  quote?: string | null;
  page?: number | null;
  /** Where the paper names what was asked about, when the quote does not. */
  names?: { quote: string; page: number } | null;
}

/** What is said of a cell without a proven answer. */
export function unproven(c: Cell): "matrix.not_stated" | "matrix.unproven" | "matrix.named" | "matrix.no_proof" {
  if (c.status === "not_stated") return "matrix.not_stated";
  if (c.value) return "matrix.unproven";
  return c.names ? "matrix.named" : "matrix.no_proof";
}

/** Preset column sets. */
export const PRESETS: { id: string; kinds: MatrixKind[] }[] = [
  { id: "ml", kinds: ["datasets", "metrics", "baselines", "hyperparameters"] },
  { id: "pico", kinds: ["population", "intervention", "comparison", "outcome"] },
];

/** A column by what it asks: columns may come, go and move, their cells stay theirs. */
export const columnKey = (c: Column): string => (c.kind === "custom" ? `custom:${(c.question ?? "").trim()}` : c.kind);

export const cellKey = (paper: string, column: Column): string => `${paper}:${columnKey(column)}`;

/** One cell to fill. */
export interface Todo {
  paper: string;
  column: Column;
}

/** The cells that are not there yet, row by row. */
export function missing(papers: string[], columns: Column[], cells: ReadonlyMap<string, Cell>): Todo[] {
  return papers.flatMap((paper) => columns.filter((c) => !cells.has(cellKey(paper, c))).map((column) => ({ paper, column })));
}

/** How a cell went: `stop` when no other can go better (no model, the person stopped). */
export type Went = "done" | "failed" | "stop";

/** So many failures in a row, and the model is not there at all. */
const IN_A_ROW = 4;

/** Fill cells, `atOnce` at the same time. One that fails does not hold back the rest. Says whether
 *  all were tried. */
export async function fillAll(todo: Todo[], atOnce: number, fill: (t: Todo) => Promise<Went>): Promise<boolean> {
  let next = 0;
  let failures = 0;
  let stopped = false;
  const worker = async (): Promise<void> => {
    while (!stopped) {
      const t = todo[next];
      if (!t) return;
      next += 1;
      const went = await fill(t);
      failures = went === "failed" ? failures + 1 : 0;
      if (went === "stop" || failures >= IN_A_ROW) stopped = true;
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, atOnce) }, worker));
  return !stopped;
}

/** A cell as text in an export: the value and where it stands, or that there is no proven one. */
export function cellText(c: Cell | undefined, say: (k: ReturnType<typeof unproven>) => string, page: (n: number) => string): string {
  if (!c) return "";
  const at = c.page ?? c.names?.page;
  const text = c.status === "stated" ? (c.value ?? "") : [say(unproven(c)), c.value].filter(Boolean).join(" ");
  return at ? `${text} (${page(at)})` : text;
}

/** The matrix as a table: a header row, then one row per paper. */
export function matrixTable(
  papers: { id: string; title: string }[],
  columns: { column: Column; name: string }[],
  cells: ReadonlyMap<string, Cell>,
  words: { paper: string; say: (k: ReturnType<typeof unproven>) => string; page: (n: number) => string },
): ExportTable {
  return {
    header_rows: 1,
    rows: [
      [{ text: words.paper }, ...columns.map((c) => ({ text: c.name }))],
      ...papers.map((p) => [{ text: p.title }, ...columns.map((c) => ({ text: cellText(cells.get(cellKey(p.id, c.column)), words.say, words.page) }))]),
    ],
  };
}
