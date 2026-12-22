// What is looked up once per id and kept, until the thing it names changes.

export interface Kept<T> {
  get(id: string): Promise<T>;
  /** The thing changed: ask again next time. */
  forget(id: string): void;
}

/** `load` once per id; a failed lookup gives `missing` and is not kept. */
export function keptById<T>(load: (id: string) => Promise<T>, missing: (id: string) => T): Kept<T> {
  const all = new Map<string, Promise<T>>();
  return {
    get(id) {
      let p = all.get(id);
      if (!p) {
        const asked: Promise<T> = load(id).catch(() => {
          if (all.get(id) === asked) all.delete(id);
          return missing(id);
        });
        p = asked;
        all.set(id, p);
      }
      return p;
    },
    forget: (id) => void all.delete(id),
  };
}
