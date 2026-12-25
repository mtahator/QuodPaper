// The transparent words over the pages (design language §9.10), made a few at a time.
//
// A dense page has more than a thousand words. Made in one go for every page that comes by, they hold
// up the frames of a fast scroll; so they are made in short turns, those of the page in view first, and
// not at all for a page that is gone before its turn, and only while the paper rests (`rest.ts`). Their places are in points; the layer's `--scale`
// makes them pixels, so a zoom changes one value and not every word.

import type { PageText } from "@quodpaper/bindings";

import { paperMoves } from "./rest.ts";
import { FIT_PX, fitX } from "./textfit.ts";

type Word = PageText["words"][number];

/** How long one turn may take (ms): a frame at 60 a second has 16. */
const TURN_MS = 5;
/** Words between two looks at the clock. Few: the first letter of a font can take longer than a whole turn. */
const AT_ONCE = 5;

export interface WordsJob {
  /** Lower goes first (0: the page in the middle of the view). */
  priority: () => number;
  /** Make some more; true when all are made. */
  some: () => boolean;
}

/** Runs jobs in short turns, the most urgent first. `later` starts the next turn, `now` is a clock (both for tests). */
export function inTurns(later: (turn: () => void) => void, now: () => number, turnMs = TURN_MS): (job: WordsJob) => () => void {
  const waiting = new Set<WordsJob>();
  let planned = false;
  const plan = (): void => {
    if (planned || waiting.size === 0) return;
    planned = true;
    later(turn);
  };
  const turn = (): void => {
    planned = false;
    const end = now() + turnMs;
    while (waiting.size > 0 && now() < end) {
      const [first] = [...waiting].sort((a, b) => a.priority() - b.priority());
      if (first?.some()) waiting.delete(first);
    }
    plan();
  };
  return (job) => {
    waiting.add(job);
    plan();
    return () => void waiting.delete(job);
  };
}

/** Where the word of a span begins and ends, without the brackets, commas and quotes around it. */
export function wordIn(text: string): [number, number] {
  const m = /[\p{L}\p{N}](?:.*[\p{L}\p{N}\p{M}])?/su.exec(text);
  return m ? [m.index, m.index + m[0].length] : [0, text.length];
}

/** After a double click on a word: some web views (seen on Windows Server) take the words of a page, which
 *  stand side by side without a space, for one long word. Then only the word clicked on is selected. */
export function keepOneWord(target: EventTarget | null): void {
  const span = (target as HTMLElement | null)?.closest<HTMLElement>(".text-layer span[data-page]");
  const text = span?.firstChild;
  const sel = window.getSelection();
  if (!span || !text || !sel || sel.rangeCount === 0 || sel.isCollapsed) return;
  const { startContainer, endContainer } = sel.getRangeAt(0);
  if (span.contains(startContainer) && span.contains(endContainer)) return;
  const [from, to] = wordIn(span.textContent ?? "");
  sel.setBaseAndExtent(text, from, text, to);
}

/** `text` with a space for each sign no font has (some papers' formulas hold control characters, and
 *  pieces of tall brackets from a font's private letters): the
 *  browser looks through every font for one, up to 0.4 s, for a letter nobody sees. As long as before,
 *  so that a place in the word stays the same. */
export const drawable = (text: string): string => text.replace(/[\p{Cc}\p{Cn}\p{Co}]/gu, (c) => " ".repeat(c.length));

/** Points as pixels at the layer's scale. */
const px = (points: number): string => `calc(${points}px * var(--scale))`;

function wordSpan(page: number, w: Word, text: string): HTMLSpanElement {
  const e = document.createElement("span");
  // A Persian word is laid out right to left, so the pointer at its right edge is at its first letter
  // (the paper's text, not the interface).
  e.dir = "auto";
  e.dataset.page = String(page);
  e.dataset.start = String(w.start);
  e.dataset.end = String(w.end);
  const h = w.rect.y1 - w.rect.y0;
  const size = h * 0.85;
  // Laid out at the size it is measured at, then made as small as the print: a web view that rounds the
  // letters to whole pixels (Linux) would otherwise make a word up to 4 px wider or narrower than its place.
  const small = size / FIT_PX;
  const sx = small * fitX(text, size, w.rect.x1 - w.rect.x0);
  const high = `${h / small}px`;
  e.style.cssText = `left:${px(w.rect.x0)};top:${px(w.rect.y0)};height:${high};line-height:${high};font-size:${FIT_PX}px;transform:scale(calc(${sx} * var(--scale)), calc(${small} * var(--scale)))`;
  e.textContent = text;
  return e;
}

const add = inTurns((turn) => void window.setTimeout(() => paperMoves.atRest(turn), 0), () => performance.now());

/** Fill `layer` with the words of a page; returns a function that stops and empties it. */
export function fillWords(layer: HTMLElement, pt: PageText, priority: () => number): () => void {
  const chars = Array.from(pt.text);
  let at = 0;
  const stop = add({
    priority,
    some: () => {
      const part = document.createDocumentFragment();
      const to = Math.min(at + AT_ONCE, pt.words.length);
      for (; at < to; at++) {
        const w = pt.words[at] as Word;
        part.append(wordSpan(pt.page, w, drawable(chars.slice(w.start, w.end).join("").replace("\u00ad", ""))));
      }
      layer.append(part);
      // Laid out here, a few at a time: left for later, the words of several pages were laid out in one go in the
      // middle of a scroll (156 ms).
      void layer.offsetWidth;
      return at >= pt.words.length;
    },
  });
  return () => {
    stop();
    layer.replaceChildren();
  };
}
