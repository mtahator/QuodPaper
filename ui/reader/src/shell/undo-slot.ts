// The Library's last change (a removal, a move, a sort), undone once: by the Undo in its toast or
// by Ctrl+Z on the Library, whichever comes first. A newer change takes its place. Pure.

export interface UndoSlot {
  /** Keep a change's undo as the last one; returns what the toast's Undo runs. */
  keep(undo: () => Promise<void>): () => Promise<void>;
  /** There is a change to undo. */
  has(): boolean;
  /** Undo the last change; false when there was none. */
  run(): Promise<boolean>;
}

export function undoSlot(): UndoSlot {
  let last: { undo: () => Promise<void> } | null = null;
  const take = async (entry: { undo: () => Promise<void> } | null): Promise<boolean> => {
    if (!entry || last !== entry) return false;
    last = null;
    await entry.undo();
    return true;
  };
  return {
    keep(undo) {
      const entry = { undo };
      last = entry;
      return async () => void (await take(entry));
    },
    has: () => last !== null,
    run: () => take(last),
  };
}

/** Do a change of a place (a folder in another one) and return the way back; null when it is there already:
 *  nothing is asked, and the undo of the change before stays. */
export async function moved<T>(from: T, to: T, go: (to: T) => Promise<void>): Promise<(() => Promise<void>) | null> {
  if (from === to) return null;
  await go(to);
  return () => go(from);
}

/** The Library's (kept outside the view: Ctrl+Z is the app's key). */
export const libraryUndo = undoSlot();
