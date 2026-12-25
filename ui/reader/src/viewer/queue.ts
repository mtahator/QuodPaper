// Render queue (P1.M2.VW.2): the most important first (visible pages before neighbours); a job
// whose page left the view is cancelled before or during work.
//
// Two lanes (design language §17.2, review 2026-11-15): background jobs (previews of pages
// ahead) have slots of their own, so they can never take the slots the page in view needs —
// the engine serves them only when it has nothing more important to do, and they may wait.

import { paperMoves } from "./rest.ts";

export interface Job {
  /** Lower runs first (0 = visible). */
  priority: () => number;
  /** Background work (previews ahead): its own slots, never blocking visible pages. */
  background?: boolean;
  /** Do the work; `signal` is aborted when the job is cancelled. */
  run: (signal: AbortSignal) => Promise<void>;
}

interface Entry {
  job: Job;
  ctrl: AbortController;
}

const SLOTS = { interactive: 2, background: 2 };
const waiting: Entry[] = [];
const running = { interactive: 0, background: 0 };
/** Drawings under way. */
const drawing = new Set<Entry>();
/** What waits for the pages in view to be drawn. */
const after = new Set<() => void>();

function lane(e: Entry): "interactive" | "background" {
  return e.job.background ? "background" : "interactive";
}

/** In view, not a neighbour. */
const inView = (e: Entry): boolean => e.job.priority() < 1;

function pump(): void {
  waiting.sort((a, b) => a.job.priority() - b.job.priority());
  for (let i = 0; i < waiting.length; ) {
    const e = waiting[i] as Entry;
    const l = lane(e);
    if (e.ctrl.signal.aborted) {
      waiting.splice(i, 1);
      continue;
    }
    // A page that flies by is not drawn sharp: the one the reader stops at must not wait for it.
    // Nor for its neighbours: the engine draws one page at a time, so side by side both come late.
    const later = l === "interactive" && (paperMoves.flying() || (!inView(e) && [...drawing].some(inView)));
    if (running[l] >= SLOTS[l] || later) {
      i += 1;
      continue;
    }
    waiting.splice(i, 1);
    running[l] += 1;
    if (l === "interactive") drawing.add(e);
    void e.job
      .run(e.ctrl.signal)
      .catch(() => {})
      .finally(() => {
        running[l] -= 1;
        drawing.delete(e);
        pump();
      });
  }
  if (after.size > 0 && ![...drawing, ...waiting.filter((e) => lane(e) === "interactive")].some(inView)) {
    const all = [...after];
    after.clear();
    for (const job of all) job();
  }
}

paperMoves.onSlower(pump);

/** Queue a job; returns a function that cancels it. */
export function enqueue(job: Job): () => void {
  const e: Entry = { job, ctrl: new AbortController() };
  waiting.push(e);
  queueMicrotask(pump);
  return () => {
    e.ctrl.abort();
    const i = waiting.indexOf(e);
    if (i >= 0) waiting.splice(i, 1);
  };
}

/** Do `job` when no page in view waits for its drawing: the engine does one thing at a time, and a page is seen
 *  before its words are needed. */
export function afterDrawing(job: () => void): void {
  after.add(job);
  queueMicrotask(pump);
}

/** Jobs not started yet (for tests and the debug overlay). */
export function pending(): number {
  return waiting.length;
}
