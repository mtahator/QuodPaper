// When the library's list is asked for, and which answer counts. Free of the host, so it is tested alone.

/** Asks now, or, for typed text, when the typing pauses; a later ask takes the place of a waiting one. */
export function asksWhenTold(ask: () => void, pause = 150): (typed: boolean) => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return (typed) => {
    clearTimeout(timer);
    if (typed) timer = setTimeout(ask, pause);
    else ask();
  };
}

/** Is this change text being typed? A click (a folder, a tag, the order, an emptied field) is not. */
export const isTyped = (patch: { query?: string }): boolean => !!patch.query && Object.keys(patch).length === 1;

/** Ask, and take only the newest answer: who asked earlier waits for the newer one. */
export function newestOnly<T>(ask: () => Promise<T>, take: (answer: T) => void): () => Promise<void> {
  let asked = 0;
  let newest: Promise<void> = Promise.resolve();
  return () => {
    const mine = ++asked;
    newest = ask().then(
      (answer) => (mine === asked ? take(answer) : newest),
      (e: unknown) => {
        if (mine === asked) throw e;
        return newest;
      },
    );
    return newest;
  };
}

/** The tags typed (with commas between) are the ones that are there: nothing to change, nothing to undo. */
export function sameTags(there: string[], typed: string): boolean {
  const now = typed.split(",").map((x) => x.trim().replace(/\s+/g, " ")).filter((x) => x !== "");
  return new Set(now).size === new Set(there).size && now.every((x) => there.includes(x));
}
