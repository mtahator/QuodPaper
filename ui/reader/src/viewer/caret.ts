// Which letter a drag is at (design language §9.10). The words over a page are placed one by one, so
// over an empty place (between the parts of an equation, beside a short line) the browser takes a word
// from anywhere on the page. Here the letter is found by where it is printed. Pure, but for the two
// functions at the end.

import type { PageText } from "@quodpaper/bindings";

type Line = PageText["lines"][number];

/** A line, and how far to the sides a place still belongs to it: as far as the lines next to it go. */
interface Reach {
  line: Line;
  x0: number;
  x1: number;
}

/** How many lines before and after a short one are looked at for the width of its column. */
const NEAR = 40;

/** The sides of the column a line is in: those of the widest line around it that spans it, before or
 *  after it in the text, whichever is narrower, so a title over both columns does not count. */
function columnOf(pt: PageText, i: number): [number, number] {
  const own = pt.lines[i]?.rect ?? { x0: 0, x1: 0 };
  const widest = (step: number): [number, number] | null => {
    let [x0, x1] = [own.x0, own.x1];
    for (let k = 1; k <= NEAR; k++) {
      const r = pt.lines[i + k * step]?.rect;
      if (!r) break;
      if (r.x0 <= x0 + 1 && r.x1 >= x1 - 1) [x0, x1] = [r.x0, r.x1];
    }
    return x1 - x0 > own.x1 - own.x0 + 2 ? [x0, x1] : null;
  };
  const [a, b] = [widest(-1), widest(1)];
  return (a && b ? (a[1] - a[0] < b[1] - b[0] ? a : b) : (a ?? b)) ?? [own.x0, own.x1];
}

const reaches = new WeakMap<object, Reach[]>();

function reachesOf(pt: PageText): Reach[] {
  let all = reaches.get(pt);
  if (all) return all;
  all = pt.lines.map((line, i) => {
    let [x0, x1] = columnOf(pt, i);
    for (const near of [pt.lines[i - 1], pt.lines[i + 1]]) {
      if (!near) continue;
      const high = line.rect.y1 - line.rect.y0;
      const gap = Math.max(near.rect.y0 - line.rect.y1, line.rect.y0 - near.rect.y1);
      const [before, after] = [near.rect.x1 < line.rect.x0, near.rect.x0 > line.rect.x1];
      // Two pieces of one row (a formula and its number) share the space between them.
      if (gap < 0 && before) x0 = Math.min(x0, (near.rect.x1 + line.rect.x0) / 2);
      if (gap < 0 && after) x1 = Math.max(x1, (near.rect.x0 + line.rect.x1) / 2);
      if (gap > high * 1.5 || before || after) continue;
      x0 = Math.min(x0, near.rect.x0);
      x1 = Math.max(x1, near.rect.x1);
    }
    return { line, x0, x1 };
  });
  reaches.set(pt, all);
  return all;
}

const outside = (v: number, a: number, b: number): number => Math.max(a - v, v - b, 0);
const RTL = /[\p{Script=Arabic}\p{Script=Hebrew}]/u;

/** The place between two characters of the page's text nearest to `x`, `y` (points), or null on a page without text. */
export function caretAt(pt: PageText, x: number, y: number): number | null {
  let best: Line | null = null;
  let least = Infinity;
  for (const { line, x0, x1 } of reachesOf(pt)) {
    const r = line.rect;
    // Up and down counts more than sideways; of two that are as near, the one whose letters are nearer.
    const cost = Math.hypot(outside(x, x0, x1), 3 * outside(y, r.y0, r.y1)) + 0.02 * outside(x, r.x0, r.x1);
    if (cost < least) [best, least] = [line, cost];
  }
  if (!best) return null;
  let at: number | null = null;
  let near = Infinity;
  for (let i = best.start; i < best.end; i++) {
    const b = pt.boxes[i];
    if (!b) continue;
    const d = outside(x, b[0] ?? 0, b[2] ?? 0);
    if (d >= near) continue;
    near = d;
    at = i;
  }
  const b = at === null ? null : pt.boxes[at];
  if (at === null || !b) return best.start;
  const right = x > ((b[0] ?? 0) + (b[2] ?? 0)) / 2;
  const letter = charsOf(pt)[at] ?? "";
  return right !== RTL.test(letter) ? at + 1 : at;
}

const letters = new WeakMap<object, string[]>();
function charsOf(pt: PageText): string[] {
  let all = letters.get(pt);
  if (!all) letters.set(pt, (all = Array.from(pt.text)));
  return all;
}

/** The word a place between characters is in, and where in its shown text: which drops the word's
 *  first soft hyphen and counts UTF-16 units. Between two words it is the nearer one's edge. */
export function inWord(pt: PageText, at: number): { start: number; offset: number } | null {
  let lo = 0;
  let hi = pt.words.length;
  // The first word that ends at or after the place.
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if ((pt.words[mid]?.end ?? 0) < at) lo = mid + 1;
    else hi = mid;
  }
  const w = pt.words[lo] ?? pt.words[pt.words.length - 1];
  if (!w) return null;
  const chars = charsOf(pt).slice(w.start, w.end);
  const hyphen = chars.indexOf("\u00ad");
  const to = Math.min(Math.max(at - w.start, 0), chars.length);
  return { start: w.start, offset: chars.slice(0, to).filter((_, i) => i !== hyphen).join("").length };
}

/** A place between two characters of a page. */
export interface LetterPlace {
  page: number;
  at: number;
}

/** The place nearest to a point of the window, on the page under it or, between pages, the nearest one. */
export function letterAt(scroller: HTMLElement, texts: (page: number) => PageText | undefined, scale: number, x: number, y: number): LetterPlace | null {
  let best: { page: number; box: DOMRect } | null = null;
  let least = Infinity;
  for (const el of scroller.querySelectorAll<HTMLElement>(".page[data-page]")) {
    const box = el.getBoundingClientRect();
    const far = Math.hypot(outside(x, box.left, box.right), outside(y, box.top, box.bottom));
    if (far < least) [best, least] = [{ page: Number(el.dataset.page), box }, far];
  }
  const pt = best && texts(best.page);
  const at = best && pt ? caretAt(pt, (x - best.box.left) / scale, (y - best.box.top) / scale) : null;
  return best && at !== null ? { page: best.page, at } : null;
}

/** Select from one place to another, whichever comes first. False when their words are not made (yet, or any more). */
export function selectLetters(scroller: HTMLElement, texts: (page: number) => PageText | undefined, from: LetterPlace, to: LetterPlace): boolean {
  const spot = (p: LetterPlace): [Node, number] | null => {
    const pt = texts(p.page);
    const word = pt && inWord(pt, p.at);
    const node = word && scroller.querySelector(`.text-layer span[data-page="${p.page}"][data-start="${word.start}"]`)?.firstChild;
    return node ? [node, Math.min(word.offset, node.textContent?.length ?? 0)] : null;
  };
  const [a, b] = [spot(from), spot(to)];
  const s = window.getSelection();
  if (!a || !b || !s) return false;
  // Said again only when it is another one: each change is told to the page.
  if (s.anchorNode !== a[0] || s.anchorOffset !== a[1] || s.focusNode !== b[0] || s.focusOffset !== b[1]) s.setBaseAndExtent(...a, ...b);
  return true;
}
