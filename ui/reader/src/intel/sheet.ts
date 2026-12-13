// Supplementary sheets (plan 2026-12-12 C7): CSV and TSV read as rows, searched, filtered per
// column and sorted for a virtualised grid; and which attached file a mention such as "Table S2"
// or "Supplementary Data 1" names. Pure, so it is tested without the app.

/** Rows of a CSV (RFC 4180: quoted fields, doubled quotes, line breaks inside quotes) or TSV. */
export function parseDelimited(text: string, sep: "," | "\t"): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  const t = text.startsWith("\uFEFF") ? text.slice(1) : text;
  for (let i = 0; i < t.length; i += 1) {
    const c = t[i];
    if (quoted) {
      if (c === '"') {
        if (t[i + 1] === '"') {
          field += '"';
          i += 1;
        } else quoted = false;
      } else field += c;
    } else if (c === '"' && field === "") quoted = true;
    else if (c === sep) {
      row.push(field);
      field = "";
    } else if (c === "\n" || c === "\r") {
      if (c === "\r" && t[i + 1] === "\n") i += 1;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
    } else field += c;
  }
  if (field !== "" || row.length > 0) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

/** A cell as a number when it is only one ("1,234.5", "−0.7", "45%"). */
export function numberOf(cell: string): number | null {
  const t = cell.trim().replace(/[\u2212\u2013]/g, "-").replace(/,/g, "").replace(/%$/, "");
  if (!/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(t)) return null;
  return Number(t);
}

export interface SheetQuery {
  /** Words that must stand somewhere in the row. */
  search?: string;
  /** Per column: text the cell must contain. */
  filters?: Record<number, string>;
  sort?: { col: number; dir: 1 | -1 } | null;
}

/** Indexes of the body rows (after the header row) that a query keeps, in order. */
export function sheetView(body: string[][], q: SheetQuery): number[] {
  const words = (q.search ?? "").toLowerCase().split(/\s+/).filter(Boolean);
  const filters = Object.entries(q.filters ?? {})
    .map(([c, v]) => [Number(c), v.toLowerCase().trim()] as const)
    .filter(([, v]) => v !== "");
  const out: number[] = [];
  for (let i = 0; i < body.length; i += 1) {
    const r = body[i] ?? [];
    if (filters.some(([c, v]) => !(r[c] ?? "").toLowerCase().includes(v))) continue;
    if (words.length > 0) {
      const all = r.join("\t").toLowerCase();
      if (!words.every((w) => all.includes(w))) continue;
    }
    out.push(i);
  }
  const s = q.sort;
  if (s) {
    const key = (i: number): string => body[i]?.[s.col] ?? "";
    out.sort((a, b) => {
      const x = numberOf(key(a));
      const y = numberOf(key(b));
      // Numbers first in either direction; text after them.
      if (x !== null && y === null) return -1;
      if (x === null && y !== null) return 1;
      const c = x !== null && y !== null ? x - y : key(a).localeCompare(key(b));
      return c * s.dir || a - b;
    });
  }
  return out;
}

export interface Attached {
  name: string;
  kind: "pdf" | "csv" | "tsv";
}

/** A name in words that compare: lower case, "Suppl." / "Fig." / "Tab." spelled out, no extension. */
export function plainName(name: string): string {
  return name
    .toLowerCase()
    .replace(/\.(pdf|csv|tsv|txt|tab)$/, "")
    .replace(/[_\-.]+/g, " ")
    .replace(/\bsuppl?\b|\bsupp\b/g, "supplementary")
    .replace(/\bfigs?\b/g, "figure")
    .replace(/\btabs?\b/g, "table")
    .replace(/\bfigures\b/g, "figure")
    .replace(/\btables\b/g, "table")
    .replace(/\s+/g, " ")
    .trim();
}

/** The kind word and number a mention names: "Table S2" → ["table", "s2"]. */
export function namedBy(mention: string): { kind: string; number: string } | null {
  const m = /(figure|table|data|note|movie|video|file|dataset)\s+(s?\d+[a-z]?)\b/.exec(plainName(mention));
  return m ? { kind: m[1] ?? "", number: m[2] ?? "" } : null;
}

/** The attached sheet a mention names, by its file name; else the SI PDF to look in; else null. */
export function attachmentFor<A extends Attached>(mention: string, files: readonly A[]): { file: A; label: string | null } | null {
  const named = namedBy(mention);
  if (!named) return null;
  const sheet = files.find((f) => {
    if (f.kind === "pdf") return false;
    const n = plainName(f.name);
    return new RegExp(`\\b${named.kind}\\s+${named.number}\\b`).test(n) || (named.kind === "data" && new RegExp(`\\b(data|dataset)\\s+${named.number}\\b`).test(n));
  });
  if (sheet) return { file: sheet, label: null };
  // In an SI PDF the item is found by its label ("Table S2", "Figure S7").
  const pdf = files.find((f) => f.kind === "pdf");
  if (pdf && (named.kind === "figure" || named.kind === "table")) {
    const kind = named.kind === "figure" ? "Figure" : "Table";
    return { file: pdf, label: `${kind} ${named.number.toUpperCase()}` };
  }
  return null;
}

/** The object whose label is `label` ("Fig. S7" is "Figure S7"). */
export function findLabelled<O extends { label?: string | null }>(objects: readonly O[], label: string): O | null {
  const want = plainName(label);
  return objects.find((o) => o.label && plainName(o.label).replace(/[:.]$/, "") === want) ?? null;
}
