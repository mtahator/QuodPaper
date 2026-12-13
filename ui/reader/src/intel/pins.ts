// Pinned cards (plan 2026-12-12 C4): a figure, table, equation, region, reference or term card
// kept in a pane at the side of the page, per paper, while the paper is open. The list logic is
// pure (tested without the app); the store below holds it for the open papers.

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
  return !a.rect && !b.rect && a.title === b.title && (a.text ?? "") === (b.text ?? "");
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

const [all, setAll] = createSignal<Record<string, Pin[]>>({});
let next = 1;

export const pinsOf = (paper: string): Pin[] => all()[paper] ?? [];

export function pin(paper: string, p: Omit<Pin, "id">): void {
  setAll((m) => ({ ...m, [paper]: added(m[paper] ?? [], { ...p, id: `pin${next++}` }) }));
}

export function unpin(paper: string, id: string): void {
  setAll((m) => ({ ...m, [paper]: removed(m[paper] ?? [], id) }));
}

export function togglePin(paper: string, id: string): void {
  setAll((m) => ({ ...m, [paper]: toggled(m[paper] ?? [], id) }));
}

/** Pins are kept while their paper is open: those of closed papers go. */
export function keepPinsOf(open: readonly string[]): void {
  setAll((m) => Object.fromEntries(Object.entries(m).filter(([k]) => open.includes(k))));
}
