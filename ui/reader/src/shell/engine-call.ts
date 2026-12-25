// One life for a call to the engine: its id, asking it to stop, leaving it, dropping a late
// answer, what has streamed so far, and how it failed. Free of the host, so it is tested alone.

import { createSignal } from "solid-js";

/** Why a call failed. */
export interface Failure {
  /** The engine's kind (`no_model`, `network_off`, …), else the bus code (`cancelled`, …). */
  kind: string;
  message: string;
  cause: unknown;
}

export function failureOf(e: unknown): Failure {
  const err = (e as { error?: { code?: string; kind?: string } } | null)?.error;
  const kind = (err?.code === "failed" ? err.kind : err?.code) ?? "";
  return { kind, message: String((e as Error | null)?.message ?? e), cause: e };
}

export const needsModel = (kind: string): boolean => kind === "no_model" || kind === "no_runtime";

/** The model was asked, twice, and wrote nothing. */
export const saidNothing = (kind: string): boolean => kind === "empty_answer";

export type Outcome<T> = { ok: true; value: T } | { ok: false; failure: Failure };

export interface EngineCall<P> {
  /** The id of the call being waited for. */
  id: () => string | null;
  busy: () => boolean;
  /** What has streamed in so far (none when idle). */
  partial: () => P | null;
  /** How the last call failed; a cancelled one did not. */
  error: () => Failure | null;
  /** Start a call, leaving the one before. `null` when it was left meanwhile: do nothing then. */
  run: <T>(call: (id: string) => Promise<T>, first?: P) => Promise<Outcome<T> | null>;
  /** A streamed event of call `id`; dropped unless it is the one waited for. */
  stream: (id: string, change: (before: P | null) => P) => void;
  /** Ask the engine to stop and still wait for what it answers. */
  cancel: () => void;
  /** Stop and leave: a later answer is dropped. */
  stop: () => void;
}

export function createCall<P = never>(cancelCall: (id: string) => unknown): EngineCall<P> {
  const [id, setId] = createSignal<string | null>(null);
  const [partial, setPartial] = createSignal<P | null>(null);
  const [error, setError] = createSignal<Failure | null>(null);
  const cancel = (): void => {
    const now = id();
    if (now) void cancelCall(now);
  };
  const idle = (): void => {
    setId(null);
    setPartial(null);
  };
  const stop = (): void => {
    cancel();
    idle();
  };
  return {
    id,
    busy: () => id() !== null,
    partial,
    error,
    cancel,
    stop,
    stream(of, change) {
      if (id() === of) setPartial(() => change(partial()));
    },
    async run(call, first) {
      stop();
      const mine = crypto.randomUUID();
      setError(null);
      setPartial(() => first ?? null);
      setId(mine);
      try {
        const value = await call(mine);
        return id() === mine ? { ok: true, value } : null;
      } catch (e) {
        if (id() !== mine) return null;
        const failure = failureOf(e);
        if (failure.kind !== "cancelled") setError(failure);
        return { ok: false, failure };
      } finally {
        // The caller reads the partial text above; it goes once the call is over.
        if (id() === mine) idle();
      }
    },
  };
}
