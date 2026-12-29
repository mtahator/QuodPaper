// The levels of the library map (docs/design/plan-0.3.2.md, *Levels of the map*): the topics
// drawn are those of the level chosen, and one that is opened gives way to its parts. The papers
// keep their places; only the shapes, their names and their colours change. Pure, so it is
// tested without a window.

import type { LibraryMap, MapField } from "@quodpaper/bindings";

export type Level = "broad" | "medium" | "detailed";

/** A topic by where the engine gave it: its level (0 is the broad one) and its place there. */
export interface TopicAt {
  level: number;
  index: number;
}

/** A topic as shown: where it is from, its colour, and whether it has parts to open. */
export interface Topic extends MapField {
  at: TopicAt;
  /** Hue (0–360); a part has one near its topic's. */
  hue: number;
  /** Lighter or darker than its topic, −1 to 1, so parts beside each other differ. */
  tone: number;
  /** How many parts it has on the next level where it is divided; 0 when it is never. */
  parts: number;
}

/** The map with the topics that are shown in place of the broad ones. */
export interface ShownMap extends Omit<LibraryMap, "fields"> {
  fields: Topic[];
}

/** Topic hues, one per topic in order; far apart so neighbouring topics differ. */
export const FIELD_HUES = [212, 150, 32, 280, 350, 190, 60, 310, 110, 250, 14, 168];

type Levelled = Pick<LibraryMap, "fields" | "finer">;

const all = (m: Levelled): MapField[][] => [m.fields, ...(m.finer ?? []).map((l) => l.fields)];

/** The levels a map has, the broad one first; one alone is no choice. */
export function levelsOf(m: Levelled): Level[] {
  return m.fields.length ? ["broad", ...(m.finer ?? []).map((l) => l.name)] : [];
}

/** The level shown for the one the person chose: it, else the next finer one, else the finest. */
export function levelShown(m: Levelled, chosen: Level): number {
  const order: Level[] = ["broad", "medium", "detailed"];
  const has = levelsOf(m);
  const at = has.findIndex((l) => order.indexOf(l) >= order.indexOf(chosen));
  return at < 0 ? Math.max(0, has.length - 1) : at;
}

/** The parts of a topic: its topics on the next level where it is not there as it is. */
export function partsOf(m: Levelled, at: TopicAt): TopicAt[] {
  const levels = all(m);
  let one = at;
  for (let level = at.level + 1; level < levels.length; level++) {
    const inside = (levels[level] ?? []).flatMap((f, index) => (f.within === one.index ? [{ level, index }] : []));
    const only = inside[0];
    if (!only) return [];
    if (inside.length > 1) return inside;
    one = only;
  }
  return [];
}

/** A topic's colour: its broad topic's hue, turned a little for each part beside it. */
function colour(m: Levelled, at: TopicAt): { hue: number; tone: number } {
  const levels = all(m);
  if (at.level === 0) return { hue: FIELD_HUES[at.index % FIELD_HUES.length] ?? 212, tone: 0 };
  const within = levels[at.level]?.[at.index]?.within ?? 0;
  const above = colour(m, { level: at.level - 1, index: within });
  const beside = (levels[at.level] ?? []).flatMap((f, i) => (f.within === within ? [i] : []));
  if (beside.length < 2) return above;
  const step = beside.indexOf(at.index) - (beside.length - 1) / 2;
  const turn = Math.min(at.level === 1 ? 24 : 12, 60 / beside.length);
  return { hue: (above.hue + step * turn + 360) % 360, tone: Math.max(-1, Math.min(1, above.tone + (step % 2 === 0 ? -0.5 : 0.5) * Math.sign(step || 1))) };
}

/** A topic of the map as it is shown. */
export function topicAt(m: Levelled, at: TopicAt): Topic | null {
  const f = all(m)[at.level]?.[at.index];
  return f ? { ...f, at, ...colour(m, at), parts: partsOf(m, at).length } : null;
}

/** The map at a level, each topic of `opened` (one inside the other) given by its parts. */
export function mapAt(m: LibraryMap, level: number, opened: readonly TopicAt[]): ShownMap {
  const same = (a: TopicAt, b: TopicAt): boolean => a.level === b.level && a.index === b.index;
  let shown: TopicAt[] = (all(m)[level] ?? []).map((_, index) => ({ level, index }));
  for (const o of opened) {
    const parts = partsOf(m, o);
    if (parts.length) shown = shown.flatMap((s) => (same(s, o) ? parts : [s]));
  }
  const fields = shown.flatMap((at) => topicAt(m, at) ?? []);
  const of = new Map(fields.flatMap((f, i) => f.papers.map((p) => [p, i] as const)));
  return { ...m, fields, papers: m.papers.map((p, i) => ({ ...p, field: of.get(i) ?? null })) };
}

/** A topic opened on one map, on the map made after it: the one that holds most of its papers. */
export function reopened(was: LibraryMap, now: LibraryMap, at: TopicAt): TopicAt | null {
  const had = new Set((all(was)[at.level]?.[at.index]?.papers ?? []).map((i) => was.papers[i]?.paper));
  let best: { at: TopicAt; share: number } | null = null;
  all(now).forEach((fields, level) => {
    if (level !== at.level) return;
    fields.forEach((f, index) => {
      const same = f.papers.filter((i) => had.has(now.papers[i]?.paper ?? "")).length;
      const share = same / Math.max(had.size, f.papers.length, 1);
      if (share > (best?.share ?? 0.5)) best = { at: { level, index }, share };
    });
  });
  const found = best as { at: TopicAt } | null;
  return found && partsOf(now, found.at).length ? found.at : null;
}
