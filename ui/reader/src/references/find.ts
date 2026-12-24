// Finding every reference of the open paper by itself (P1.M6.UI.5): one entry after another, one
// paper at a time, until all are known, the person stops it, or the sources cannot be reached.

/** What a run needs from the app (tests stand in for it). */
export interface Finder {
  /** The entries still to look up, by index. */
  waiting: (paper: string) => Promise<number[]>;
  /** Look one up; it throws when no source could be asked. */
  one: (paper: string, index: number) => Promise<void>;
  /** Told of every step, and of the end (`null`). */
  progress: (p: Progress | null) => void;
}
export interface Progress {
  paper: string;
  done: number;
  of: number;
}

/** After this many failures one after another, the sources are taken to be out of reach. */
const FAILURES = 3;

export interface Finding {
  /** Begin with a paper; a run with another paper ends. `asked`: the person pressed the button. */
  start: (paper: string, asked?: boolean) => Promise<void>;
  /** The person's stop: this paper is not begun again by itself. */
  stop: () => void;
  /** End the run without the person's stop (another paper, the network turned off). */
  leave: () => void;
}

export function createFinding(f: Finder): Finding {
  let run = 0;
  let current: string | null = null;
  const stopped = new Set<string>();

  const leave = (): void => {
    run += 1;
    current = null;
    f.progress(null);
  };
  return {
    leave,
    stop: () => {
      if (current) stopped.add(current);
      leave();
    },
    start: async (paper, asked = false) => {
      if (asked) stopped.delete(paper);
      if (current === paper || stopped.has(paper)) return;
      leave();
      const mine = run;
      current = paper;
      const waiting = await f.waiting(paper).catch(() => [] as number[]);
      let failed = 0;
      for (const [i, index] of waiting.entries()) {
        if (run !== mine) return;
        f.progress({ paper, done: i, of: waiting.length });
        try {
          await f.one(paper, index);
          failed = 0;
        } catch {
          failed += 1;
          if (failed >= FAILURES) break;
        }
      }
      if (run === mine) leave();
    },
  };
}
