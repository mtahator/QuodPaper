// References and scholarly sources (P1.M6.UI.4–7, design §17.15): a paper's reference list with
// what is known of each entry, the person's network choice, and the log of what was asked.

import type { NetworkEntry, NetworkSetting, ReferenceEntry, ScholarName, Work as WorkData, WorkIds, WorkLinks } from "@quodpaper/bindings";
import { t } from "@quodpaper/kit";
import { createSignal } from "solid-js";

import { bus, onBusEvent } from "../host";
import { whyOf } from "../shell/from-web";
import { type GaveUp, type Progress, createFinding } from "./find";

/** A work with every list and group present (the engine leaves empty ones out). */
export type Work = WorkData & { ids: WorkIds; links: WorkLinks; authors: string[]; sources: ScholarName[]; open_access: boolean };
/** A reference entry with its work made whole. */
export type Entry = Omit<ReferenceEntry, "work"> & { work: Work | null; resolved: boolean; unknown: boolean };

/** Fill in what the engine left out. */
export function whole(w: WorkData): Work {
  return { ...w, ids: w.ids ?? {}, links: w.links ?? {}, authors: w.authors ?? [], sources: w.sources ?? [], open_access: w.open_access ?? false };
}
const entry = (r: ReferenceEntry): Entry => ({ ...r, work: r.work ? whole(r.work) : null, resolved: r.resolved ?? false, unknown: r.unknown ?? false });

const [network, setNetworkSignal] = createSignal<{ allowed: boolean; air_gapped: boolean }>({ allowed: false, air_gapped: false });
const setting = (s: NetworkSetting): { allowed: boolean; air_gapped: boolean } => ({ allowed: s.allowed ?? false, air_gapped: s.air_gapped ?? false });
const [netLog, setNetLog] = createSignal<NetworkEntry[]>([]);
/** A request was made in the last few seconds (status line). */
const [netBusy, setNetBusy] = createSignal(false);

export { netBusy, netLog, network };

let started = false;
let quiet: ReturnType<typeof setTimeout> | undefined;

/** Read the network choice and follow requests as they are made. */
export function startNetwork(): void {
  if (started) return;
  started = true;
  void bus("knowledge.network_setting", null)
    .then((s) => setNetworkSignal(setting(s)))
    .catch(() => undefined);
  void onBusEvent("knowledge.network", (e) => {
    if (e.kind === "knowledge.network_changed") return void setNetworkSignal(setting(e.data as NetworkSetting));
    const entry = e.data as NetworkEntry;
    setNetLog((l) => [entry, ...l].slice(0, 500));
    if (!entry.cached && (entry.purpose ?? "source") === "source") {
      setNetBusy(true);
      clearTimeout(quiet);
      quiet = setTimeout(() => setNetBusy(false), 2500);
    }
  });
}

/** The log as the engine keeps it. */
export async function loadNetLog(): Promise<void> {
  setNetLog(await bus("knowledge.network_log", { limit: 500 }).catch(() => []));
}

/** Allow or stop asking scholarly sources. */
export async function setNetwork(s: NetworkSetting): Promise<void> {
  // Merged with what is set: allowing the web never turns the air-gap off by the way.
  setNetworkSignal(setting(await bus("knowledge.set_network", { ...network(), ...s })));
  refs.clear();
}

const refs = new Map<string, Promise<Entry[]>>();

/** A paper's reference list (kept until something is looked up). */
export function referencesOf(paper: string): Promise<Entry[]> {
  let p = refs.get(paper);
  if (!p) {
    p = bus("knowledge.references", { paper })
      .then((l) => l.map(entry))
      .catch(() => []);
    refs.set(paper, p);
  }
  return p;
}

/** One entry as a work: looked up when the network is allowed, else from the entry. */
export async function resolve(paper: string, index: number): Promise<Work> {
  const w = whole(await bus("knowledge.resolve_reference", { paper, index, network: network().allowed }));
  if (network().allowed) {
    refs.delete(paper);
    setFound((m) => new Map(m).set(`${paper}:${index}`, w.sources.some((s) => s !== "entry") ? w : null));
  }
  return w;
}

/** How far the finding of a paper's references is; null when none are being found. */
const [finding, setFinding] = createSignal<Progress | null>(null);
/** The last run that gave up before its end, and why. */
const [gaveUp, setGaveUp] = createSignal<GaveUp | null>(null);
/** What was found since the list was read, by paper and entry (null: no source knows it). */
const [found, setFound] = createSignal<ReadonlyMap<string, Work | null>>(new Map());
/** Counts the lists matched as a whole: a list on screen is read again. */
const [matched, setMatched] = createSignal(0);
export { finding, gaveUp, matched };

/** An entry as it is known now. */
export function known(paper: string, r: Entry): Entry {
  const w = found().get(`${paper}:${r.index}`);
  if (w === undefined || r.resolved) return r;
  return w ? { ...r, work: w, resolved: true, unknown: false } : { ...r, unknown: true };
}

const finder = createFinding({
  waiting: async (paper) => {
    // The whole list at once first, from what the sources say the paper cites.
    const matched = await bus("knowledge.match_references", { paper }).catch(() => 0);
    if (matched > 0) {
      refs.delete(paper);
      setMatched((n) => n + 1);
    }
    return (await referencesOf(paper)).filter((r) => !r.resolved && !r.unknown).map((r) => r.index);
  },
  one: async (paper, index) => {
    await resolve(paper, index);
  },
  progress: setFinding,
  gaveUp: setGaveUp,
});

/** Find every reference of a paper; `asked` when the person pressed the button. */
export function findReferences(paper: string, asked = false): void {
  if (network().allowed && !network().air_gapped) void finder.start(paper, asked);
}
/** The person's stop. */
export const stopFinding = finder.stop;
/** End it for now (no paper is open, or the network was turned off). */
export const leaveFinding = finder.leave;

/** Papers citing a work, or related to it. */
export async function citing(work: Work): Promise<Work[]> {
  return (await bus("knowledge.citing", { work, limit: 10 })).map(whole);
}
export async function related(work: Work): Promise<Work[]> {
  return (await bus("knowledge.related", { work, limit: 10 })).map(whole);
}
/** Works matching words. */
export async function search(query: string, limit = 5): Promise<Work[]> {
  return (await bus("knowledge.scholar_search", { query, limit })).map(whole);
}

/** The search for a title in Google Scholar, opened in the browser (it answers no program). */
export const googleScholar = (title: string): string => `https://scholar.google.com/scholar?q=${encodeURIComponent(title)}`;

/** Whether a free copy can be asked for: an address is known, or its number at PubMed Central. */
export const hasCopy = (w: Pick<WorkData, "open_access" | "links" | "ids"> | null | undefined): boolean =>
  !!w?.open_access && !!(w.links?.pdf ?? w.links?.copies?.[0] ?? w.ids?.pmcid);

/** Why a free copy was not added, in words. */
export function noCopy(e: unknown): string {
  const why = whyOf(e);
  return why ? t(`web.why.${why}`) : String((e as Error | null)?.message ?? e);
}

/** Add a work's open-access copy to the library; the new paper's id. */
export async function fetchCopy(work: Work): Promise<string> {
  const r = await bus("knowledge.fetch_fulltext", { work });
  return r.paper;
}

let opener: (id: string) => void = () => undefined;
/** How a paper of the library is opened in a tab (set by the app). */
export function useOpener(f: (id: string) => void): void {
  opener = f;
}
/** Open a paper of the library in a tab. */
export function openPaper(id: string): void {
  opener(id);
}

/** "Raissi, Perdikaris, Karniadakis · J. Comput. Phys. · 2019". */
export function byline(w: Work): string {
  const a = w.authors.length > 3 ? `${w.authors.slice(0, 3).join(", ")} et al.` : w.authors.join(", ");
  return [a, w.venue, w.year].filter((x) => x !== undefined && x !== null && x !== "").join(" · ");
}

