// One listener at the host for the whole window. Each part of the interface follows its own events,
// and a listener each meant more than twenty calls to the host before the first page.

/** Give what one source sends to everybody who asked. The source is started once, with the first. */
export function fanOut<T>(start: (give: (value: T) => void) => Promise<unknown>): (f: (value: T) => void) => Promise<() => void> {
  const all = new Set<(value: T) => void>();
  let started: Promise<unknown> | null = null;
  return async (f) => {
    // Its own entry, so that the same function may be given twice.
    const own = (value: T): void => f(value);
    all.add(own);
    started ??= start((value) => {
      for (const give of [...all]) {
        // One that fails does not take the event from the others.
        try {
          give(value);
        } catch (e) {
          reportError(e);
        }
      }
    });
    try {
      await started;
    } catch (e) {
      started = null;
      all.delete(own);
      throw e;
    }
    return () => void all.delete(own);
  };
}
