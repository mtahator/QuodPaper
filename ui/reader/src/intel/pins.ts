// Pinned cards (plan 2026-12-12 C4, changed 2026-12-14): a figure, table, equation, region,
// reference or term card kept in a pane at the side of the page. One list for the whole reader,
// kept between sessions: a figure pinned in one paper is there while another is read. The list
// logic is pure (tested without the app); the store below holds and keeps it.

import type { BlobRef } from "@electropaper/bindings";
import { createSignal } from "solid-js";

export interface PinRect {
  page: number;
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** One pinned card. */
export interface Pin {
  id: string;
  /** The paper it was pinned from, and its title for the card. */
  paper: string;
  paperTitle?: string;
  title: string;
  /** Icon name of the card it came from. */
  icon: string;
  /** Where it is in the paper. */
  page: number;
  y: number;
  /** The file and the place drawn (figures, tables, equations, regions). */
  file?: BlobRef;
  rect?: PinRect;
  /** Text shown (references, terms; a figure's caption). */
  text?: string;
  collapsed?: boolean;
}

/** The same thing pinned twice is one pin. */
export function sameThing(a: Omit<Pin, "id">, b: Omit<Pin, "id">): boolean {
  if (a.rect && b.rect) return a.file?.hash === b.file?.hash && a.rect.page === b.rect.page && Math.abs(a.rect.x0 - b.rect.x0) < 1 && Math.abs(a.rect.y0 - b.rect.y0) < 1;
  return !a.rect && !b.rect && a.paper === b.paper && a.title === b.title && (a.text ?? "") === (b.text ?? "");
}

/** The list with `pin` added at the end, unless it is there already. */
export function added(list: readonly Pin[], pin: Pin): Pin[] {
  return list.some((p) => sameThing(p, pin)) ? [...list] : [...list, pin];
}

export function removed(list: readonly Pin[], id: string): Pin[] {
  return list.filter((p) => p.id !== id);
}

export function toggled(list: readonly Pin[], id: string): Pin[] {
  return list.map((p) => (p.id === id ? { ...p, collapsed: !p.collapsed } : p));
}

/** Width in device pixels to draw a pinned picture at: the pane's width times its zoom, sharp on
 *  this screen, in steps so a small change does not draw it again. */
export function drawWidth(paneWidth: number, zoom: number, ratio: number): number {
  const want = Math.max(200, paneWidth * zoom * ratio);
  return Math.min(2400, Math.ceil(want / 200) * 200);
}

/** Pins read back from what was kept; anything not a pin is left out. */
export function readPins(kept: string | null): Pin[] {
  try {
    const list: unknown = JSON.parse(kept ?? "[]");
    if (!Array.isArray(list)) return [];
    return list.filter((p): p is Pin => !!p && typeof p.id === "string" && typeof p.paper === "string" && typeof p.title === "string" && typeof p.page === "number");
  } catch {
    return [];
  }
}

const KEPT = "ep.pins";
const HIDDEN = "ep.pins.hidden";
const store = (): Storage | null => (typeof localStorage === "undefined" ? null : localStorage);

const [all, setAll] = createSignal<Pin[]>(readPins(store()?.getItem(KEPT) ?? null));
const [hidden, setHiddenSignal] = createSignal(store()?.getItem(HIDDEN) === "1");
let next = Date.now();

function keep(list: Pin[]): void {
  setAll(list);
  store()?.setItem(KEPT, JSON.stringify(list));
}

/** Every pin, from every paper, oldest first. */
export const pins = (): Pin[] => all();

export function pin(paper: string, p: Omit<Pin, "id" | "paper">, paperTitle?: string): void {
  keep(added(all(), { ...p, paper, ...(paperTitle ? { paperTitle } : {}), id: `pin${next++}` }));
  setPinsHidden(false);
}

export function unpin(id: string): void {
  keep(removed(all(), id));
}

export function togglePin(id: string): void {
  keep(toggled(all(), id));
}

/** The pane slid into the side of the page (a drawer), or out. */
export const pinsHidden = (): boolean => hidden();
export function setPinsHidden(on: boolean): void {
  setHiddenSignal(on);
  store()?.setItem(HIDDEN, on ? "1" : "0");
}
