// What a viewer chose, kept in browser storage under one key. A per-viewer convenience: the app
// works the same without it, so nothing here ever throws.

/** How a value is written as the stored text. */
export interface Codec<T> {
  parse: (raw: string) => unknown;
  format: (v: T) => string;
}

/** As JSON (the default). */
const AS_JSON: Codec<unknown> = { parse: (raw) => JSON.parse(raw) as unknown, format: (v) => JSON.stringify(v) };
/** A word as it is, without quotes. */
export const AS_TEXT: Codec<unknown> = { parse: (raw) => raw, format: (v) => String(v) };

export interface Kept<T> {
  /** What was kept, or the fallback when nothing usable is there; `unreadable` when storage
   *  cannot be read at all. */
  read: (unreadable?: T) => T;
  write: (v: T) => void;
  forget: () => void;
}

/** The value kept under `key`: read back only when `valid` accepts it, else `fallback`. */
export function kept<T>(key: string, fallback: T, valid: (v: unknown) => boolean, codec: Codec<T> = AS_JSON): Kept<T> {
  return {
    read(unreadable = fallback) {
      let raw: string | null | undefined;
      try {
        raw = globalThis.localStorage?.getItem(key);
      } catch {
        return unreadable;
      }
      try {
        if (raw === null || raw === undefined) return fallback;
        const v = codec.parse(raw);
        return valid(v) ? (v as T) : fallback;
      } catch {
        return fallback;
      }
    },
    write(v) {
      try {
        globalThis.localStorage?.setItem(key, codec.format(v));
      } catch {
        // Not kept; the choice holds while the app is open.
      }
    },
    forget() {
      try {
        globalThis.localStorage?.removeItem(key);
      } catch {
        // As above.
      }
    },
  };
}

/** One of a few words, for `valid`. */
export const oneOf =
  (words: readonly unknown[]) =>
  (v: unknown): boolean =>
    words.includes(v);
