// The details of papers (authors, year, journal) from scholarly sources, in the background: one
// paper after another, each once. The engine decides whether a paper may be asked about.

/** What a run needs from the app (tests stand in for it). */
export interface Lookups {
  /** Papers that were never looked up, by id. */
  waiting: () => Promise<string[]>;
  /** Look one up; it throws when a source could not be asked. */
  one: (paper: string) => Promise<unknown>;
  /** The person allows asking sources. */
  allowed: () => boolean;
}

/** After this many failures one after another, the sources are taken to be out of reach. */
const FAILURES = 3;

/** The sources asked to be left alone for a while: the rest waits for another time. */
const asksToWait = (e: unknown): boolean => (e as { error?: { kind?: string } } | null)?.error?.kind === "sources_wait";

/** `begin`: look up what waits; while a run goes on, it looks again at its end. */
export function createLookups(l: Lookups): { begin: () => Promise<void> } {
  /** Asked in this session: one that could not be had is not asked over and over. */
  const asked = new Set<string>();
  let running = false;
  let again = false;

  const run = async (): Promise<void> => {
    let failed = 0;
    for (const paper of (await l.waiting()).filter((p) => !asked.has(p))) {
      if (!l.allowed()) return;
      try {
        await l.one(paper);
        asked.add(paper);
        failed = 0;
      } catch (e) {
        failed += 1;
        if (asksToWait(e) || failed >= FAILURES) {
          again = false;
          return;
        }
        asked.add(paper);
      }
    }
  };
  return {
    begin: async () => {
      again = true;
      if (running) return;
      running = true;
      try {
        while (again && l.allowed()) {
          again = false;
          await run();
        }
      } catch {
        // The library could not be read: another time.
      } finally {
        running = false;
      }
    },
  };
}
