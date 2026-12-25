// The lists of the Library follow what changed: an event names its paper or its folders, and only
// these are renewed. Free of the host, so it is tested alone.

import type { Collection, Paper, TagCount } from "@quodpaper/bindings";

import { newestOnly } from "./library-filter.ts";

/** What the list shows. */
export interface Shows {
  query: string;
  collection: string | null;
  unfiled: boolean;
  tag: string | null;
  sort: "added" | "opened" | "title";
}

/** Home shows the papers in no folder; a search, a tag and a folder look further. */
export const onlyUnfiled = (f: Shows): boolean => f.unfiled && !f.query && !f.tag && !f.collection;

/** ASCII only, as the engine's order and search are. */
const lower = (s: string): string => s.replace(/[A-Z]/g, (c) => c.toLowerCase());
const title = (p: Paper): string => lower(p.title ?? p.original_name);

/** Does the paper have the tag and the words asked for? Folders are not its own to tell. */
export function fits(p: Paper, f: Shows): boolean {
  const tag = lower((f.tag ?? "").trim());
  if (tag && !(p.tags ?? []).some((x) => lower(x) === tag)) return false;
  const text = lower(`${p.title ?? ""} ${JSON.stringify(p.authors ?? [])} ${p.doi ?? ""} ${p.original_name}`);
  const words = f.query.split(/\s+/).filter(Boolean).slice(0, 8);
  return words.every((w) => text.includes(w.toLowerCase()));
}

/** The engine's order (`workspace.list_papers`). */
function before(a: Paper, b: Paper, sort: Shows["sort"]): number {
  const text = (x: string, y: string): number => (x < y ? -1 : x > y ? 1 : 0);
  const added = b.added_ms - a.added_ms;
  const first =
    sort === "title" ? text(title(a), title(b)) : sort === "opened" ? (b.opened_ms ?? -1) - (a.opened_ms ?? -1) || added : added;
  return first || text(a.id, b.id);
}

/** The list with one paper renewed; `null` when only the engine can tell whether it belongs. */
export function withPaper(list: Paper[], p: Paper, f: Shows, isNew: boolean): Paper[] | null {
  const at = list.findIndex((x) => x.id === p.id);
  if (!fits(p, f)) return at < 0 ? list : list.filter((x) => x.id !== p.id);
  if (at < 0 && f.collection) {
    // A paper just added is in no folder, and a change of its details moves no paper to another;
    // but it may have been in this one, without the words or the tag it has now.
    return !isNew && (f.query || f.tag) ? null : list;
  }
  if (at < 0 && onlyUnfiled(f) && !isNew) return list;
  return [...list.filter((x) => x.id !== p.id), p].sort((a, b) => before(a, b, f.sort));
}

/** An event of the bus. */
export interface Told {
  kind: string;
  data: unknown;
}

export interface Library {
  shows: () => Shows;
  papers: () => Promise<Paper[]>;
  collections: () => Promise<Collection[]>;
  tags: () => Promise<TagCount[]>;
  listed: () => Paper[];
  setPapers: (p: Paper[]) => void;
  setCollections: (c: Collection[]) => void;
  setTags: (t: TagCount[]) => void;
  /** Papers whose details are known now, to look for what is missing; `listed`: the whole list. */
  seen: (p: Paper[], listed: boolean) => void;
  failed?: (e: unknown) => void;
}

export interface Follower {
  /** Everything again: when the library opens, or when events were missed. */
  all: () => Promise<void>;
  /** The papers again: when something else is to be shown. */
  papers: () => Promise<void>;
  /** The Library is shown again. Reading says no event (it would be one for each scroll), so the
   *  order "last opened" is asked for here. */
  shown: () => void;
  /** An event that came; those within a moment are taken together. */
  told: (e: Told) => void;
}

/** Keeps the lists in step with the events. */
export function following(lib: Library, pause = 50): Follower {
  let waiting: Told[] = [];
  /** Events taken while a list was on its way: its answer may be older than they are. */
  let since: Told[] = [];
  let asking = 0;
  /** The tags each paper had, to renew the tags only when they changed. */
  const had = new Map<string, string>();
  /** Papers taken out: a late change of one does not bring it back. */
  const gone = new Set<string>();
  const tagsOf = (p: Paper): string => (p.tags ?? []).join("\n");

  /** The list with these events in it; `null`: it must be asked for. */
  function patched(list: Paper[], events: Told[]): Paper[] | null {
    let now: Paper[] | null = list;
    for (const e of events) {
      if (e.kind === "workspace.paper_removed") {
        const { paper } = e.data as { paper: string };
        now = now.some((p) => p.id === paper) ? now.filter((p) => p.id !== paper) : now;
      } else {
        const p = e.data as Paper;
        if (!gone.has(p.id)) now = withPaper(now, p, lib.shows(), e.kind === "workspace.paper_added");
      }
      if (!now) return null;
    }
    return now;
  }

  const papers = newestOnly(
    () => {
      since = [];
      asking++;
      return lib.papers().finally(() => asking--);
    },
    (list) => {
      const now = patched(list, since) ?? list;
      since = [];
      for (const p of now) had.set(p.id, tagsOf(p));
      lib.setPapers(now);
      lib.seen(now, true);
    },
  );
  const collections = newestOnly(lib.collections, lib.setCollections);
  const tags = newestOnly(lib.tags, lib.setTags);
  const all = async (): Promise<void> => {
    await Promise.all([papers(), collections(), tags()]);
  };

  function take(): void {
    const events = waiting;
    waiting = [];
    if (events.some((e) => e.kind === "bus.missed")) {
      // One of them may have brought a paper back.
      gone.clear();
      void all().catch(lib.failed);
      return;
    }
    const about = events.filter((e) => e.kind.startsWith("workspace.paper_"));
    const folders = events.filter((e) => e.kind === "workspace.folders_changed");
    const removed = about.some((e) => e.kind === "workspace.paper_removed");
    const shows = lib.shows();
    const moved = folders.some((e) => (e.data as { papers: string[] }).papers.length > 0);

    // Said of the papers, also when the list is asked for: later changes are held against it.
    for (const e of about) {
      if (e.kind === "workspace.paper_removed") gone.add((e.data as { paper: string }).paper);
      else if (e.kind === "workspace.paper_added") gone.delete((e.data as Paper).id);
    }
    const now = moved && (shows.collection || onlyUnfiled(shows)) ? null : patched(lib.listed(), about);
    if (!now) void papers().catch(lib.failed);
    else {
      if (asking) since.push(...about);
      if (now !== lib.listed()) lib.setPapers(now);
    }

    // The numbers beside the folders and the tags.
    if (folders.length > 0 || removed) void collections().catch(lib.failed);
    let retag = removed;
    const renewed = new Map<string, Paper>();
    for (const e of about) {
      if (e.kind === "workspace.paper_removed") continue;
      const p = e.data as Paper;
      // One that was added counts anew, also when it was there before.
      if ((e.kind === "workspace.paper_added" ? "" : had.get(p.id)) !== tagsOf(p)) retag = true;
      had.set(p.id, tagsOf(p));
      renewed.set(p.id, p);
    }
    if (retag) void tags().catch(lib.failed);
    if (renewed.size > 0) lib.seen([...renewed.values()], false);
  }

  return {
    all,
    papers,
    shown() {
      if (lib.shows().sort === "opened") void papers().catch(lib.failed);
    },
    told(e) {
      if (!/^(bus\.missed|workspace\.(paper_(added|changed|removed)|folders_changed))$/.test(e.kind)) return;
      waiting.push(e);
      // The first one starts the moment: later ones do not make it longer.
      if (waiting.length === 1) setTimeout(take, pause);
    },
  };
}
