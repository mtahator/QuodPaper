// The cross-paper matrix (plan 2026-12-12 C9): rows are papers, columns are questions; cells come
// from `knowledge.matrix_cell`. Pure: the column names and the table to export.

import type { ExportTable } from "./table-export";

export type MatrixKind = "datasets" | "metrics" | "baselines" | "hyperparameters" | "population" | "intervention" | "comparison" | "outcome" | "custom";

export interface Column {
  kind: MatrixKind;
  question?: string;
}

export interface Cell {
  status: "stated" | "not_stated";
  value?: string | null;
  quote?: string | null;
  page?: number | null;
}

/** Preset column sets. */
export const PRESETS: { id: string; kinds: MatrixKind[] }[] = [
  { id: "ml", kinds: ["datasets", "metrics", "baselines", "hyperparameters"] },
  { id: "pico", kinds: ["population", "intervention", "comparison", "outcome"] },
];

export const cellKey = (paper: string, column: number): string => `${paper}:${column}`;

/** A cell as text in an export: the value and where it stands, or "Not stated". */
export function cellText(c: Cell | undefined, notStated: string, page: (n: number) => string): string {
  if (!c) return "";
  if (c.status !== "stated" || !c.value) return notStated;
  return c.page ? `${c.value} (${page(c.page)})` : c.value;
}

/** The matrix as a table: a header row, then one row per paper. */
export function matrixTable(
  papers: { id: string; title: string }[],
  names: string[],
  cells: ReadonlyMap<string, Cell>,
  words: { paper: string; notStated: string; page: (n: number) => string },
): ExportTable {
  return {
    header_rows: 1,
    rows: [
      [{ text: words.paper }, ...names.map((n) => ({ text: n }))],
      ...papers.map((p) => [{ text: p.title }, ...names.map((_, c) => ({ text: cellText(cells.get(cellKey(p.id, c)), words.notStated, words.page) }))]),
    ],
  };
}
