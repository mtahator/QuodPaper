// Work on a paper that is done once and stops when the paper is left: the model checking its links.
// Free of the host, so it is tested alone.

export interface OnceEach {
  /** Do it for this paper, unless it was done or is being done; `again` does it anew. */
  start: (paper: string, again?: boolean) => Promise<void>;
  /** The papers that are open now: work on one that was open and no longer is stops. */
  open: (papers: readonly string[]) => void;
}

/** `work` gets the id of its call; `cancel` stops the call of that id. */
export function onceEach(work: (paper: string, id: string, again: boolean) => Promise<unknown>, cancel: (id: string) => unknown): OnceEach {
  const done = new Set<string>();
  const running = new Map<string, string>();
  let before = new Set<string>();
  return {
    async start(paper, again = false) {
      if (running.has(paper) || (!again && done.has(paper))) return;
      const id = crypto.randomUUID();
      running.set(paper, id);
      try {
        await work(paper, id, again);
        // Stopped at its very end it is done all the same; asking once more then costs nothing.
        if (running.get(paper) === id) done.add(paper);
      } catch {
        // It is tried again the next time the paper is opened.
      } finally {
        if (running.get(paper) === id) running.delete(paper);
      }
    },
    open(papers) {
      const now = new Set(papers);
      for (const p of before) {
        const id = running.get(p);
        if (now.has(p) || !id) continue;
        running.delete(p);
        void cancel(id);
      }
      before = now;
    },
  };
}
