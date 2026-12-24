// Pinned cards (plan 2026-12-12 C4, changed 2026-12-14): a figure, table, equation, region,
// reference or term card kept in a pane at the side of the page. One list for the whole reader,
// kept between sessions: a figure pinned in one paper is there while another is read. The list
// logic is pure (tested without the app); the store below holds and keeps it.

import type { BlobRef } from "@quodpaper/bindings";
import { AS_TEXT, kept, oneOf } from "@quodpaper/kit/kept";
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

/** The pin window, floating over the page like a sticky note (px from the view's top left). */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
/** Where the window may be: the page's area without its scroll bars. */
export interface Area {
  w: number;
  h: number;
}
export type Edge = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw" | "move";

const GAP = 8;
export const MIN_W = 220;
export const MIN_H = 160;

/** The window where it was put, kept inside the area and clear of the scroll bars; with none put,
 *  at the right of the page from top to bottom. */
export function placed(box: Box | null, area: Area): Box {
  const maxW = Math.max(MIN_W, area.w - 2 * GAP);
  const maxH = Math.max(MIN_H, area.h - 2 * GAP);
  if (!box) {
    const w = Math.min(340, Math.max(area.w * 0.4, MIN_W), maxW);
    return { x: Math.max(GAP, area.w - GAP - w), y: GAP, w, h: maxH };
  }
  const w = Math.min(Math.max(box.w, MIN_W), maxW);
  const h = Math.min(Math.max(box.h, MIN_H), maxH);
  const x = Math.min(Math.max(box.x, GAP), Math.max(GAP, area.w - GAP - w));
  const y = Math.min(Math.max(box.y, GAP), Math.max(GAP, area.h - GAP - h));
  return { x, y, w, h };
}

/** The window moved by its head, or resized from an edge or corner, by (dx, dy). */
export function dragged(from: Box, edge: Edge, dx: number, dy: number, area: Area): Box {
  if (edge === "move") return placed({ ...from, x: from.x + dx, y: from.y + dy }, area);
  let { x, y, w, h } = from;
  const right = x + w;
  const bottom = y + h;
  if (edge.includes("e")) w = Math.min(Math.max(MIN_W, w + dx), area.w - GAP - x);
  if (edge.includes("s")) h = Math.min(Math.max(MIN_H, h + dy), area.h - GAP - y);
  if (edge.includes("w")) {
    x = Math.min(Math.max(GAP, x + dx), right - MIN_W);
    w = right - x;
  }
  if (edge.includes("n")) {
    y = Math.min(Math.max(GAP, y + dy), bottom - MIN_H);
    h = bottom - y;
  }
  return { x, y, w, h };
}

/** A kept window, or none (docked at the right) when it is not one. */
export function readBox(kept: string | null): Box | null {
  try {
    const b = JSON.parse(kept ?? "null") as Box | null;
    return b && [b.x, b.y, b.w, b.h].every((n) => typeof n === "number" && Number.isFinite(n)) ? b : null;
  } catch {
    return null;
  }
}

// Each is read back by its own reader, which drops what is not a pin or a window.
const KEPT = kept<Pin[]>("ep.pins", [], () => true, { parse: readPins, format: (v) => JSON.stringify(v) });
const HIDDEN = kept<"0" | "1">("ep.pins.hidden", "0", oneOf(["0", "1"]), AS_TEXT);
const BOX = kept<Box | null>("ep.pins.box", null, () => true, { parse: readBox, format: (v) => JSON.stringify(v) });

const [all, setAll] = createSignal<Pin[]>(KEPT.read());
const [hidden, setHiddenSignal] = createSignal(HIDDEN.read() === "1");
let next = Date.now();

function keep(list: Pin[]): void {
  setAll(list);
  KEPT.write(list);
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

const [box, setBoxSignal] = createSignal<Box | null>(BOX.read());
/** Where the window was put (none: docked at the right). */
export const pinBox = (): Box | null => box();
export function setPinBox(b: Box | null): void {
  setBoxSignal(b);
  if (b) BOX.write(b);
  else BOX.forget();
}

/** The window folded into its button in the top bar, or open. */
export const pinsHidden = (): boolean => hidden();
export function setPinsHidden(on: boolean): void {
  setHiddenSignal(on);
  HIDDEN.write(on ? "1" : "0");
}
