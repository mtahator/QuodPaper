// The queue of model downloads: one at a time, each of which can be stopped, gone on with and
// thrown away. No interface and no host here; `state.ts` connects both.

export type DownloadState = "waiting" | "running" | "stopped" | "failed" | "done";

export interface Download {
  id: string;
  label: string;
  /** Bytes here, and all bytes (0: not known). */
  received: number;
  total: number;
  state: DownloadState;
  error?: string;
}

export interface Spec {
  id: string;
  label: string;
  total: number;
  received?: number;
  /** Download it and put it to use; rejects with `stopped` when it was stopped. */
  run: () => Promise<void>;
}

export interface Host {
  /** Ask a running download to end; its `run` then rejects. */
  stop: (id: string) => Promise<void>;
  /** Delete what an unfinished download left. */
  discard: (id: string) => Promise<void>;
  changed: (list: Download[]) => void;
}

/** What the host answers for a download that was stopped. */
export const STOPPED = "stopped";

export function createQueue(host: Host) {
  let list: Download[] = [];
  const specs = new Map<string, Spec>();
  const waiting = new Map<string, ((ok: boolean) => void)[]>();
  const stopping = new Set<string>();
  let active: Promise<void> | null = null;

  const get = (id: string): Download | undefined => list.find((d) => d.id === id);
  const publish = (next: Download[]): void => {
    list = next;
    host.changed(list);
  };
  const set = (id: string, change: Partial<Download>): void => publish(list.map((d) => (d.id === id ? { ...d, ...change } : d)));
  const settle = (id: string, ok: boolean): void => {
    const all = waiting.get(id) ?? [];
    waiting.delete(id);
    for (const f of all) f(ok);
  };

  const one = async (d: Download): Promise<void> => {
    set(d.id, { state: "running", error: undefined });
    let ok = false;
    try {
      await specs.get(d.id)?.run();
      ok = true;
      set(d.id, { state: "done", received: get(d.id)?.total ?? 0 });
    } catch (e) {
      const why = String((e as Error)?.message ?? e);
      if (why === STOPPED || stopping.has(d.id)) set(d.id, { state: "stopped" });
      else set(d.id, { state: "failed", error: why });
    }
    stopping.delete(d.id);
    active = null;
    settle(d.id, ok);
    pump();
  };
  const pump = (): void => {
    if (active) return;
    const next = list.find((d) => d.state === "waiting");
    if (next) active = one(next);
  };

  /** Ask for a download; resolves when it ends, with whether it is complete. */
  const add = (spec: Spec): Promise<boolean> =>
    new Promise((answer) => {
      specs.set(spec.id, spec);
      waiting.set(spec.id, [...(waiting.get(spec.id) ?? []), answer]);
      const now = get(spec.id);
      if (now?.state === "running" || now?.state === "waiting") return;
      const fresh: Download = { id: spec.id, label: spec.label, received: now?.received ?? spec.received ?? 0, total: spec.total || (now?.total ?? 0), state: "waiting" };
      publish(now ? list.map((d) => (d.id === spec.id ? fresh : d)) : [...list, fresh]);
      pump();
    });

  /** Stop one; what is here stays, so that it can go on later. */
  const stop = async (id: string): Promise<void> => {
    const d = get(id);
    if (d?.state === "waiting") {
      set(id, { state: "stopped" });
      settle(id, false);
    } else if (d?.state === "running") {
      stopping.add(id);
      await host.stop(id);
    }
  };

  /** Go on with one that was stopped or failed. */
  const resume = (id: string): Promise<boolean> => {
    const spec = specs.get(id);
    return spec ? add(spec) : Promise.resolve(false);
  };

  /** Stop one and delete what it left. */
  const discard = async (id: string): Promise<void> => {
    const running = get(id)?.state === "running" ? active : null;
    await stop(id);
    await running;
    // It may have become complete in the meantime: a complete model is not thrown away here.
    if (get(id)?.state !== "done") await host.discard(id);
    publish(list.filter((d) => d.id !== id));
  };

  /** Unfinished downloads found on this computer (from an earlier run). */
  const found = (all: Spec[]): void => {
    const fresh = all.filter((s) => !get(s.id) || get(s.id)?.state === "done");
    if (fresh.length === 0) return;
    for (const s of fresh) specs.set(s.id, s);
    const ids = new Set(fresh.map((s) => s.id));
    publish([...list.filter((d) => !ids.has(d.id)), ...fresh.map((s) => ({ id: s.id, label: s.label, received: s.received ?? 0, total: s.total, state: "stopped" as const }))]);
  };

  /** How far the running one is. */
  const progress = (id: string, received: number, total: number): void => {
    if (get(id)?.state === "running") set(id, { received, total: total || (get(id)?.total ?? 0) });
  };

  return { add, stop, resume, discard, found, progress };
}

/** How much of it is here, in percent. */
export const percent = (d: Pick<Download, "received" | "total">): number => (d.total > 0 ? Math.min(100, Math.round((100 * d.received) / d.total)) : 0);

/** The file name a link to a GGUF model gives, as the host makes it (`gguf_name`), or null. */
export function ggufName(url: string): string | null {
  const m = /^https:\/\/([^?#]*)/i.exec(url.trim());
  const path = m?.[1] ?? "";
  if (!path.includes("/")) return null;
  const name = (path.split("/").at(-1) ?? "").replace(/[^A-Za-z0-9._-]/g, "");
  return /\.gguf$/i.test(name) && name.length > 5 ? name : null;
}

/** Whether a model file lies directly in `folder` (the app's own, where it may be deleted). */
export function isIn(file: string, folder: string): boolean {
  const plain = (p: string): string => p.replace(/^\\\\\?\\/, "").replace(/[\\/]+/g, "/").replace(/\/$/, "").toLowerCase();
  const f = plain(file);
  return folder !== "" && f.slice(0, f.lastIndexOf("/")) === plain(folder);
}
