// Every highlight and comment of the library in one place (P1.M7.UI.4). Pure: the rows, their
// filter and the colours there are.

import { passes } from "../annotations/filter.ts";

export interface MarkRow {
  paper: string;
  title: string;
  id: string;
  page: number;
  y: number;
  kind: string;
  color: string;
  category?: string | null;
  text?: string | null;
  body: string;
}

export interface MarkFilter {
  paper?: string | null;
  color?: string | null;
  category?: string | null;
  words?: string;
}

/** The rows that pass the filter, by paper title, then page, then place. */
export function filterRows(rows: readonly MarkRow[], f: MarkFilter): MarkRow[] {
  const filter = { paper: f.paper, colors: f.color ? [f.color] : [], category: f.category, words: (f.words ?? "").split(/\s+/).filter(Boolean) };
  return rows
    .filter((r) => passes(r, filter, [r.title]))
    .sort((a, b) => a.title.localeCompare(b.title) || a.paper.localeCompare(b.paper) || a.page - b.page || a.y - b.y);
}

/** The colours used, most used first. */
export function colorsOf(rows: readonly MarkRow[]): string[] {
  const n = new Map<string, number>();
  for (const r of rows) n.set(r.color.toLowerCase(), (n.get(r.color.toLowerCase()) ?? 0) + 1);
  return [...n.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([c]) => c);
}
