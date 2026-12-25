// The summaries of the library, kept once for everyone who shows them: an event names its paper,
// that one summary is read, and the list, the brain mark, the Ask view and the open summary all
// follow. Free of the host, so it is tested alone.

import type { Digest, DigestInfo } from "@quodpaper/bindings";
import { createSignal } from "solid-js";

/** What the list says of a summary, from the summary itself. */
export const infoOf = (d: Digest): DigestInfo => ({
  paper: d.paper,
  level: d.level,
  complete: d.complete ?? false,
  // It was just made, so it is of the file as it is now.
  ready: d.level === "full" && (d.complete ?? false),
  problem: null,
  summary: d.summary ?? "",
  topics: d.topics ?? [],
  kind: d.kind ?? "",
  sections: d.sections.length,
  model: d.model ?? null,
  made_ms: d.made_ms,
});

export interface Digests {
  infos: () => ReadonlyMap<string, DigestInfo>;
  /** Read what there is, once; again only when `anew` (events were missed, a run ended). */
  load: (anew?: boolean) => Promise<void>;
  /** The summary of this paper was made or got further. */
  made: (paper: string) => void;
  /** Be told the whole summary of a paper: as it is now, and whenever it changes. */
  watch: (paper: string, show: (d: Digest | null) => void, failed: (e: unknown) => void) => () => void;
}

export function digestStore(ask: { all: () => Promise<DigestInfo[]>; one: (paper: string) => Promise<Digest | null> }): Digests {
  const [infos, setInfos] = createSignal<ReadonlyMap<string, DigestInfo>>(new Map());
  const watching = new Map<string, Set<{ show: (d: Digest | null) => void; failed: (e: unknown) => void }>>();
  /** Papers being read; true: it changed again meanwhile. */
  const reading = new Map<string, boolean>();
  let loading: Promise<void> | null = null;

  async function read(paper: string): Promise<void> {
    if (reading.has(paper)) return void reading.set(paper, true);
    do {
      reading.set(paper, false);
      try {
        const d = await ask.one(paper);
        if (d) setInfos(new Map(infos()).set(paper, infoOf(d)));
        for (const w of watching.get(paper) ?? []) w.show(d);
      } catch (e) {
        for (const w of watching.get(paper) ?? []) w.failed(e);
      }
    } while (reading.get(paper));
    reading.delete(paper);
  }

  return {
    infos,
    load(anew = false) {
      if (loading && !anew) return loading;
      const mine: Promise<void> = ask.all().then(
        (all) => {
          if (loading !== mine) return;
          // One made while the list was on its way is newer than the list says.
          const newer = all.map((i) => {
            const now = infos().get(i.paper);
            return now && now.made_ms > i.made_ms ? now : i;
          });
          setInfos(new Map(newer.map((i) => [i.paper, i])));
        },
        (e: unknown) => {
          if (loading === mine) loading = null;
          throw e;
        },
      );
      loading = mine;
      return mine;
    },
    made: (paper) => void read(paper),
    watch(paper, show, failed) {
      const w = { show, failed };
      watching.set(paper, (watching.get(paper) ?? new Set()).add(w));
      void read(paper);
      return () => void watching.get(paper)?.delete(w);
    },
  };
}
