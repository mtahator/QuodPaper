// The rows of a Markdown table, for answers and notes alike: where each cell stands in its line. The
// parser gives no node to an empty cell and ends a cell at the stroke of `$|x|$`; both would push
// what follows under the wrong column. No DOM here, so it is tested alone.

import { formulaEnd } from "./formula.ts";

/** A cell: the characters of the line it takes, without the space around them. */
export interface CellAt {
  from: number;
  to: number;
}

/** Where the code that opens at `at` ends, or -1. */
function codeEnd(line: string, at: number): number {
  const ticks = /^`+/.exec(line.slice(at))?.[0] ?? "";
  for (let i = at + ticks.length; i < line.length; ) {
    const run = /^`+/.exec(line.slice(i))?.[0].length ?? 0;
    if (run === ticks.length) return i + run;
    i += run || 1;
  }
  return -1;
}

/** The cells of one row, empty ones too. A stroke that is escaped, or stands in a formula or in
 *  code, belongs to the words. */
export function cellsOf(line: string): CellAt[] {
  const end = line.trimEnd().length;
  let start = line.length - line.trimStart().length;
  if (line[start] === "|") start++;
  const out: CellAt[] = [];
  const cell = (from: number, to: number): void => {
    const text = line.slice(from, to);
    const lead = text.length - text.trimStart().length;
    out.push(text.trim() ? { from: from + lead, to: from + text.trimEnd().length } : { from: Math.min(from + 1, to), to: Math.min(from + 1, to) });
  };
  let at = start;
  while (at < end) {
    const c = line[at];
    if (c === "|") {
      cell(start, at);
      start = ++at;
      continue;
    }
    const over = c === "$" ? formulaEnd(line, at) : c === "`" ? codeEnd(line, at) : -1;
    at = over > at ? over : at + (c === "\\" ? 2 : 1);
  }
  if (start < end) cell(start, end);
  return out;
}

/** Whether a table that stands above goes on in this line. Without a stroke it is the text after it,
 *  also when no empty line was left between them. */
export const goesOn = (line: string): boolean => line.includes("|");

/** The second line of a table, which sets the columns apart. */
export const isRule = (line: string): boolean => /^[\s>]*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(line) && line.includes("|");

export type Side = "" | "left" | "center" | "right";

/** A table as it is edited: the words of its cells (the first row is its head), and to which side
 *  each column is set. Every row has as many cells as the widest. */
export interface TableText {
  rows: string[][];
  sides: Side[];
}

const sideOf = (rule: string): Side => (/^:-*:$/.test(rule) ? "center" : rule.endsWith(":") ? "right" : rule.startsWith(":") ? "left" : "");
const RULE: Record<Side, string> = { "": "---", left: ":---", center: ":---:", right: "---:" };

/** The rows of a table's text, without what stands before it in a quote. */
export function tableOf(text: string): TableText {
  const lines = text.split("\n");
  const words = (l: string): string[] => cellsOf(l).map((c) => cellIn(l.slice(c.from, c.to)));
  const rows = lines.filter((_, i) => i !== 1).map(words);
  const wide = Math.max(1, ...rows.map((r) => r.length));
  const rule = words(lines[1] ?? "");
  return { rows: rows.map((r) => Array.from({ length: wide }, (_, i) => r[i] ?? "")), sides: Array.from({ length: wide }, (_, i) => sideOf(rule[i] ?? "")) };
}

/** The table as Markdown. */
export function tableText(t: TableText): string {
  const line = (cells: string[]): string => `| ${cells.join(" | ")} |`;
  const [head = [], ...body] = t.rows.map((r) => line(r.map(cellOut)));
  return [head, `|${t.sides.map((s) => RULE[s]).join("|")}|`, ...body].join("\n");
}

/** An empty table of so many rows (its head is one) and columns. */
export const emptyTable = (rows: number, columns: number): TableText => ({
  rows: Array.from({ length: rows }, () => Array.from({ length: columns }, () => "")),
  sides: Array.from({ length: columns }, () => ""),
});

/** The text with every stroke outside formulas and code given to `stroke`, with whether a `\` stands
 *  before it. */
function strokes(text: string, stroke: (escaped: boolean) => string): string {
  let out = "";
  for (let at = 0; at < text.length; ) {
    const c = text[at] ?? "";
    const end = c === "$" ? formulaEnd(text, at) : c === "`" ? codeEnd(text, at) : -1;
    const to = end > at ? end : at + (c === "\\" ? 2 : 1);
    const piece = text.slice(at, to);
    out += piece === "|" ? stroke(false) : piece === "\\|" ? stroke(true) : piece;
    at = to;
  }
  return out;
}

/** A cell's words as they are typed: a stroke is only a stroke there. */
export const cellIn = (raw: string): string => strokes(raw, () => "|");
/** And as they stand in the row. */
export const cellOut = (words: string): string => strokes(words.replace(/\s*\n\s*/g, " ").trim(), () => "\\|");

const blank = (t: TableText): string[] => t.sides.map(() => "");
const put = <T>(xs: T[], at: number, x: T): T[] => [...xs.slice(0, at), x, ...xs.slice(at)];
const without = <T>(xs: T[], at: number): T[] => xs.filter((_, i) => i !== at);
const moved = <T>(xs: T[], at: number, to: number): T[] => put(without(xs, at), to, xs[at] as T);

export const addRow = (t: TableText, at: number): TableText => ({ ...t, rows: put(t.rows, at, blank(t)) });
export const addColumn = (t: TableText, at: number): TableText => ({ rows: t.rows.map((r) => put(r, at, "")), sides: put(t.sides, at, "") });
/** The last row, or the last column, is not taken away: that would be the table. */
export const dropRow = (t: TableText, at: number): TableText => (t.rows.length > 1 ? { ...t, rows: without(t.rows, at) } : t);
export const dropColumn = (t: TableText, at: number): TableText => (t.sides.length > 1 ? { rows: t.rows.map((r) => without(r, at)), sides: without(t.sides, at) } : t);
export const moveRow = (t: TableText, at: number, to: number): TableText => (t.rows[to] ? { ...t, rows: moved(t.rows, at, to) } : t);
export const moveColumn = (t: TableText, at: number, to: number): TableText =>
  t.sides[to] === undefined ? t : { rows: t.rows.map((r) => moved(r, at, to)), sides: moved(t.sides, at, to) };
export const setSide = (t: TableText, column: number, side: Side): TableText => ({ ...t, sides: t.sides.map((s, i) => (i === column ? side : s)) });

/** Cells copied from a spreadsheet, or nothing when the text is not that. */
export function sheetOf(text: string): string[][] | undefined {
  const rows = text.replace(/\r/g, "").replace(/\n+$/, "").split("\n").map((l) => l.split("\t").map((c) => c.trim()));
  const wide = rows[0]?.length ?? 0;
  return wide > 1 && rows.every((r) => r.length === wide) ? rows : undefined;
}

/** These cells written from this one on; the table grows as they need. */
export function fillFrom(t: TableText, row: number, column: number, cells: string[][]): TableText {
  let out = t;
  while (out.rows.length < row + cells.length) out = addRow(out, out.rows.length);
  while (out.sides.length < column + Math.max(0, ...cells.map((r) => r.length))) out = addColumn(out, out.sides.length);
  return { ...out, rows: out.rows.map((r, y) => r.map((c, x) => cells[y - row]?.[x - column] ?? c)) };
}
