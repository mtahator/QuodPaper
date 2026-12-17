// How Discover draws its works (design connections-2026-12-16 §18.7): colour is the kind of
// work, size is citations relative to the most cited, as in Connected Papers. Pure, so it is
// tested without a window.

import type { Discovery, WorkKind } from "@electropaper/bindings";

/** One colour per kind of work; the same in every theme. */
export const KIND_COLOUR: Record<WorkKind, string> = {
  simulation: "#4f8cf7",
  experimental: "#e8893a",
  theoretical: "#9b6cf0",
  review: "#35b36b",
  field: "#d4b23a",
  data: "#1fb3a6",
  other: "#8a8f98",
};

/** Kinds in the order of the legend. */
export const KIND_ORDER: WorkKind[] = ["simulation", "experimental", "theoretical", "review", "field", "data", "other"];

/** The radius of a work: grows with the log of its citations, relative to the most cited kept. */
export function workRadius(citedBy: number | null | undefined, mostCited: number, isPaper: boolean): number {
  const top = Math.log1p(Math.max(1, mostCited));
  const share = Math.sqrt(Math.log1p(Math.max(0, citedBy ?? 0)) / top);
  const r = 3.5 + 14.5 * Math.min(1, share);
  return isPaper ? Math.max(r, 10) : r;
}

/** The kinds present, in legend order, with how many works each has. */
export function kindsPresent(d: Discovery): { kind: WorkKind; n: number }[] {
  const n = new Map<WorkKind, number>();
  for (const w of d.works) n.set(w.kind, (n.get(w.kind) ?? 0) + 1);
  return KIND_ORDER.filter((k) => n.has(k)).map((kind) => ({ kind, n: n.get(kind) ?? 0 }));
}

/** The most cited work kept. */
export function mostCited(d: Discovery): number {
  return d.works.reduce((m, w) => Math.max(m, w.work.cited_by ?? 0), 1);
}

/** A work's short name on the map: "Surname Year" when both are known, else its title cut short. */
export function workLabel(w: { title: string; authors?: string[]; year?: number | null }, max = 28): string {
  const first = (w.authors ?? [])[0]?.trim() ?? "";
  // "Given Family", "Family, Given" or "G. Family": the family name.
  const family = first.includes(",") ? (first.split(",")[0] ?? "").trim() : (first.split(/\s+/).pop() ?? "");
  const usable = /^\p{L}[\p{L}'’-]{1,}$/u.test(family);
  if (usable && w.year) return `${family}${(w.authors ?? []).length > 1 ? " et al." : ""} ${w.year}`;
  const s = w.title.replace(/\s+/g, " ").trim();
  if (s.length <= max) return s;
  const cut = s.slice(0, max - 1);
  const at = cut.lastIndexOf(" ");
  return `${(at > max * 0.5 ? cut.slice(0, at) : cut).replace(/[\s,:;–-]+$/, "")}…`;
}

/** The works of a group, the most cited first, then the most alike to the paper. */
export function byWeight(d: Discovery, ids: readonly number[]): number[] {
  return [...ids].sort((a, b) => (d.works[b]?.work.cited_by ?? -1) - (d.works[a]?.work.cited_by ?? -1) || (d.works[b]?.similarity ?? 0) - (d.works[a]?.similarity ?? 0) || a - b);
}

/** A name to read with its first letter written large ("building" → "Building"). */
export function capital(s: string): string {
  return s ? s.charAt(0).toLocaleUpperCase() + s.slice(1) : s;
}
