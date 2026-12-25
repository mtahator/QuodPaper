// Which set of a paper's marks is the newest, and when it has to be read. Every change of the marks
// answers with the new set, and the engine then says so to everybody; who has that set already has
// nothing to read. Free of the host, so it is tested alone.

/** What of an `AnnotationSet` matters here. */
export interface Marks {
  paper: string;
  /** Rises with every change of the paper's marks. */
  revision?: number;
}

export interface Current<S extends Marks> {
  /** Take a set, unless a newer one is held. */
  hold: (set: S) => void;
  /** A change made here: its answer is taken, and what is said about it meanwhile waits for it. */
  change: (paper: string, call: () => Promise<S>) => Promise<S>;
  /** The marks of a paper changed, here or elsewhere: read them when what is held is older. */
  told: (paper: string, revision: number | undefined) => void;
  /** Read them after `work`, once, whatever is said while it runs. */
  after: <T>(paper: string, work: () => Promise<T>) => Promise<T>;
}

export function current<S extends Marks>(read: (paper: string) => Promise<S | null>, put: (set: S) => void): Current<S> {
  const held = new Map<string, number>();
  const wanted = new Map<string, number>();
  const running = new Map<string, number>();

  const hold = (set: S): void => {
    if ((set.revision ?? 0) < (held.get(set.paper) ?? 0)) return;
    held.set(set.paper, set.revision ?? 0);
    put(set);
  };
  const want = (paper: string, revision: number): void => {
    wanted.set(paper, Math.max(revision, wanted.get(paper) ?? 0));
  };
  /** Do `work`; when it was the last thing under way, read what is still missing. */
  const during = async <T>(paper: string, work: () => Promise<T>): Promise<T> => {
    running.set(paper, (running.get(paper) ?? 0) + 1);
    try {
      return await work();
    } finally {
      const left = (running.get(paper) ?? 1) - 1;
      if (left > 0) running.set(paper, left);
      else running.delete(paper);
      await settle(paper);
    }
  };
  const settle = async (paper: string): Promise<void> => {
    const to = wanted.get(paper);
    if (to === undefined || running.has(paper)) return;
    wanted.delete(paper);
    if (to <= (held.get(paper) ?? -1)) return;
    await during(paper, async () => {
      // When it cannot be read, the next change brings the state back.
      const set = await read(paper).catch(() => null);
      if (set) hold(set);
    });
  };
  return {
    hold,
    change: (paper, call) =>
      during(paper, async () => {
        const set = await call();
        hold(set);
        return set;
      }),
    told(paper, revision) {
      want(paper, revision ?? Number.POSITIVE_INFINITY);
      void settle(paper);
    },
    after: (paper, work) =>
      during(paper, async () => {
        const out = await work();
        want(paper, Number.POSITIVE_INFINITY);
        return out;
      }),
  };
}
