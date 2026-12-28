// What the equations of a paper need, from what is known of them (docs/design/plan-0.3.1.md, phase
// 3). Free of the host, so it is tested alone.

import type { KnownEquation } from "@quodpaper/bindings";

/** Tokens for one equation, measured on whole papers (plan, phase 0). */
export const TOKENS_EACH = 11_200;

export interface Tally {
  all: number;
  proven: number;
  /** Not read yet: read on this computer first, free. */
  unread: KnownEquation[];
  /** Read, not proven, and no model has looked. What a person wrote or confirmed is left alone. */
  open: KnownEquation[];
  /** A model changed it and neither reading is proven: the person picks. */
  toPick: number;
}

export function tally(known: readonly KnownEquation[]): Tally {
  return {
    all: known.length,
    proven: known.filter((k) => k.read && k.check === "sure").length,
    unread: known.filter((k) => !k.read),
    open: known.filter((k) => k.read && k.check !== "sure" && !k.looked_by && !k.edited && !k.confirmed),
    toPick: known.filter((k) => k.to_pick && !k.confirmed).length,
  };
}

/** What the small mark on a picture says. The reader's own word comes before the app's proof. */
export type Mark = "confirmed" | "sure" | "compare" | "pick" | "edited" | "unread";
export const markOf = (k: KnownEquation | undefined): Mark => (!k?.read ? "unread" : k.confirmed ? "confirmed" : k.check === "sure" ? "sure" : k.edited ? "edited" : k.to_pick ? "pick" : "compare");

/** Whether *Enhance* can still do something for it. */
export const canEnhance = (k: KnownEquation | undefined): boolean => !!k && (!k.read || (k.check !== "sure" && !k.looked_by && !k.edited && !k.confirmed));

export interface Steps {
  /** Read one on this computer. */
  read: (k: KnownEquation) => Promise<void>;
  /** What is known now of the ones to enhance. */
  known: () => Promise<readonly KnownEquation[]>;
  /** May these pictures go to the model? */
  ask: (n: number) => Promise<boolean>;
  /** Have the model look at one. */
  look: (k: KnownEquation) => Promise<void>;
  stopped: () => boolean;
  /** Said before each: which part, how many are done, of how many. */
  at: (step: "reading" | "looking", done: number, of: number) => void;
  /** Whether an error ends all, as the limit of the paper does. */
  ends: (e: unknown) => boolean;
}

/** After this many faults in a row it ends: the service is gone. */
const FAULTS = 3;

/**
 * Enhance these equations: read what was never read, ask once with the number that is left, then
 * look at one after the other. What is done stays done. Throws the fault that ended it.
 */
export async function enhanceAll(s: Steps): Promise<"done" | "stopped" | "refused"> {
  const { unread } = tally(await s.known());
  for (const [i, k] of unread.entries()) {
    if (s.stopped()) return "stopped";
    s.at("reading", i, unread.length);
    // One that cannot be read is no reason to leave the others.
    await s.read(k).catch(() => undefined);
  }
  if (s.stopped()) return "stopped";
  const { open } = tally(await s.known());
  if (open.length === 0) return "done";
  if (!(await s.ask(open.length))) return "refused";
  let faults = 0;
  for (const [i, k] of open.entries()) {
    if (s.stopped()) return "stopped";
    s.at("looking", i, open.length);
    try {
      await s.look(k);
      faults = 0;
    } catch (e) {
      if (s.stopped()) return "stopped";
      if (s.ends(e) || ++faults === FAULTS || open.length === 1) throw e;
    }
  }
  return "done";
}
