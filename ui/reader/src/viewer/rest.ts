// While the hand moves the paper, only what is seen in passing is made: the pictures of the pages.
//
// Words, links and marks of a page (more than a thousand small elements on a dense one) are for a hand that
// has come to rest; made during a scroll they cost it frames. A page that flies by is gone before its sharp
// drawing is ready, and drawing it would keep the page the reader stops at waiting.

/** Without a movement for this long (ms) the paper is at rest. */
export const REST_MS = 90;
/** Without a movement for this long (ms) no page flies by any more: the page it stopped at is drawn. */
export const LANDED_MS = 40;
/** Faster than this (px per ms, about a page in 0.2 s) pages only fly by. */
const FLY = 4.5;

export interface Movement {
  /** The paper moved by `dy` px. */
  moved: (dy: number) => void;
  /** Too fast for a page to be read. */
  flying: () => boolean;
  /** Call `job` when the paper is at rest (now, if it is); returns a function that calls it off. */
  atRest: (job: () => void) => () => void;
  /** Call `job` each time the paper stops flying. */
  onSlower: (job: () => void) => void;
}

/** `now` is a clock (ms) and `later` a timer; others in tests. */
export function movement(now: () => number, later: (f: () => void, ms: number) => void): Movement {
  let last = Number.NEGATIVE_INFINITY;
  let speed = 0;
  let planned = false;
  const waiting = new Set<() => void>();
  const slower: (() => void)[] = [];
  const still = (ms = REST_MS): boolean => now() - last >= ms;
  const look = (): void => {
    planned = false;
    if (still(LANDED_MS)) calm();
    if (!still()) return plan();
    const all = [...waiting];
    waiting.clear();
    for (const job of all) job();
  };
  const plan = (): void => {
    if (planned) return;
    planned = true;
    later(look, Math.max(1, last + (still(LANDED_MS) ? REST_MS : LANDED_MS) - now()));
  };
  /** Not flying any more. */
  const calm = (): void => {
    const was = speed > FLY;
    speed = 0;
    if (was) for (const job of slower) job();
  };
  return {
    moved: (dy) => {
      const t = now();
      const was = speed > FLY;
      // Over a frame at least: several events in one frame are one movement.
      const to = Math.abs(dy) / Math.max(16, t - last);
      // The first movement after a rest is a jump or a press of the wheel, not a flight.
      speed = t - last >= REST_MS ? 0 : speed * 0.6 + to * 0.4;
      last = t;
      if (was && speed <= FLY) for (const job of slower) job();
      plan();
    },
    flying: () => speed > FLY && !still(LANDED_MS),
    atRest: (job) => {
      if (still()) {
        job();
        return () => {};
      }
      waiting.add(job);
      plan();
      return () => void waiting.delete(job);
    },
    onSlower: (job) => void slower.push(job),
  };
}

/** The paper under the hand: there is one hand, so one for the window. */
export const paperMoves = movement(() => performance.now(), (f, ms) => void window.setTimeout(f, ms));
