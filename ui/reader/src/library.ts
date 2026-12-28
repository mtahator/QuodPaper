// Library state and the import flow (the host chains two engines, Draft 2.2 §6.3):
// workspace.add_file → document.metadata → workspace.set_paper_metadata.

import type { Collection, Paper, PaperSort, ProjectInfo, TagCount } from "@quodpaper/bindings";
import { BusError } from "@quodpaper/bindings";
import { showToast, t } from "@quodpaper/kit";
import { createSignal } from "solid-js";

import { bus, onBusEvent } from "./host";
import { asksWhenTold, isTyped, sameTags } from "./library-filter";
import { following, onlyUnfiled } from "./library-refresh";
import { createLookups } from "./lookups";
import { network } from "./references/state";
import { moved } from "./shell/undo-slot";

export interface Filter {
  query: string;
  collection: string | null;
  /** Home: only the papers in no folder. */
  unfiled: boolean;
  tag: string | null;
  sort: PaperSort;
}

const [project, setProject] = createSignal<ProjectInfo | null>(null);
const [papers, setPapers] = createSignal<Paper[]>([]);
const [collections, setCollections] = createSignal<Collection[]>([]);
const [tags, setTags] = createSignal<TagCount[]>([]);
const [filter, setFilterSignal] = createSignal<Filter>({ query: "", collection: null, unfiled: true, tag: null, sort: "added" });

export { collections, filter, papers, project, tags };

export async function openDefaultLibrary(): Promise<void> {
  const opened = await bus("workspace.open_default_library", null);
  setProject(opened);
  if (opened.keys_in_log) showToast(t("library.keys_in_log"));
  await refresh();
}

/** Rename a paper (its title in the library and tabs; the file name stays); returns the way back. */
export async function renamePaper(p: Paper, title: string): Promise<() => Promise<void>> {
  await bus("workspace.set_paper_metadata", { id: p.id, title: title.trim(), source: "user" });
  return async () => {
    // An empty title is none: the paper shows its file name again.
    await bus("workspace.set_paper_metadata", { id: p.id, title: p.title ?? "", source: p.metadata_source ?? "" });
  };
}

/** Keep a paper or a folder offline (plan C3): its text stays on this computer. */
export async function setAirGap(target: { paper: string } | { collection: string }, on: boolean): Promise<void> {
  await bus("workspace.set_air_gap", { ...target, on });
}

/** A list that could not be read keeps what it shows. Before the library is open that is no fault: its opening
 *  reads the lists. */
const notRead = (e: unknown): void => {
  if (project()) console.warn("the library was not read again", e);
};

// The events of the workspace renew what they name; nothing here asks for the lists after a change.
const lists = following({
  shows: filter,
  papers: () => {
    const f = filter();
    return bus("workspace.list_papers", { limit: 1000, offset: 0, query: f.query || null, collection: f.collection, unfiled: onlyUnfiled(f), tag: f.tag, sort: f.sort });
  },
  collections: () => bus("workspace.list_collections", null),
  tags: () => bus("workspace.list_tags", null),
  listed: papers,
  setPapers,
  setCollections,
  setTags,
  failed: notRead,
  // One just added is still being read by who added it.
  seen: (p, listed) => void (filling = filling.then(() => fillFromFirstPages(listed ? p : p.filter((x) => x.metadata_source)))),
});
void onBusEvent("workspace.", lists.told).catch(() => {});
void onBusEvent("bus.missed", lists.told).catch(() => {});

/** Read papers (with the current filter), folders and tags. */
const refresh = lists.all;
/** The Library is shown: the order "last opened" follows what was read meanwhile. */
export const libraryShown = lists.shown;

/** The search for missing details: one paper at a time. */
let filling: Promise<void> = Promise.resolve();
/** Authors, year and journal from scholarly sources, for every paper of the library, once. */
const lookups = createLookups({
  waiting: async () => {
    // What a first page says comes first: it may hold the DOI.
    await filling;
    const all = await bus("workspace.list_papers", { limit: 10000, offset: 0, sort: "added" });
    return all.filter((p) => p.looked_up_ms == null && !p.air_gapped && (p.doi || p.source_url)).map((p) => p.id);
  },
  one: (paper) => bus("knowledge.look_up_paper", { paper }),
  allowed: () => network().allowed,
});
/** Look up what was never looked up, in the background; nothing is asked while sources are not allowed. */
export const lookUpDetails = (): void => void lookups.begin();
/** Papers already asked for their first page in this session. */
const asked = new Set<string>();

/** Its details came from the person or from a scholarly source. */
const settled = (p: Paper): boolean => p.metadata_source === "user" || p.metadata_source === "scholar";

/** Papers whose file names no title or DOI (most arXiv files carry none) get them from their
 *  first page, one at a time in the background (connections design §20.6); what the person gave
 *  or a scholarly source knows is never touched. */
async function fillFromFirstPages(list: Paper[]): Promise<void> {
  const missing = list.filter((p) => (!p.title || !p.doi) && !settled(p) && (p.metadata_source !== "pdf-page" || !p.title) && !asked.has(p.id));
  for (const p of missing) {
    asked.add(p.id);
    try {
      const meta = await bus("document.metadata", { file: p.file });
      // Its details may have come while the page was read, from the person or with a DOI.
      const now = await bus("workspace.get_paper", { id: p.id });
      if (settled(now)) continue;
      const title = now.title ? null : (meta.title ?? null);
      const doi = now.doi ? null : (meta.doi ?? null);
      if (title === null && doi === null) continue;
      await bus("workspace.set_paper_metadata", { id: p.id, title, authors: null, doi, pages: null, source: "pdf-page" });
      if (doi !== null) lookUpDetails();
    } catch {
      // A file that cannot be read keeps its name.
    }
  }
}

const follow = asksWhenTold(() => void lists.papers().catch(notRead));
/** Change the filter; the list follows at once, or, for typed text, when the typing pauses. */
export function setFilter(patch: Partial<Filter>): void {
  setFilterSignal({ ...filter(), ...patch });
  follow(isTyped(patch));
}

/** Add one PDF and record its metadata. Returns the paper. */
export async function importPdf(path: string, sourceUrl: string | null = null): Promise<Paper> {
  const added = await bus("workspace.add_file", { path, source_url: sourceUrl });
  if (added.already_present && added.paper.metadata_source) return added.paper;
  const meta = await bus("document.metadata", { file: added.paper.file });
  const paper = await bus("workspace.set_paper_metadata", {
    id: added.paper.id,
    title: meta.title ?? null,
    authors: (meta.authors ?? []).length > 0 ? meta.authors : null,
    doi: meta.doi ?? null,
    pages: meta.pages,
    source: "pdf-info",
  });
  lookUpDetails();
  return paper;
}

/** Why a file was not taken, in a few words, from the engine's error; `unsupported` names what
 *  the file should have been. */
export const whyNot =
  (unsupported: string) =>
  (e: unknown): string => {
    const kind = e instanceof BusError && e.error.code === "failed" ? e.error.kind : "";
    return kind === "unsupported_file" ? unsupported : kind === "not_found" ? t("file.not_found") : t("file.unreadable");
  };

/** What to call a paper. */
export const titleOf = (p: Paper | undefined): string => p?.title ?? p?.original_name ?? "";

/** Folders directly in a folder (null: at the top), by name. */
export const childrenOf = (parent: string | null): Collection[] => collections().filter((c) => (c.parent ?? null) === parent);

/** "Energy / Wind" */
export function pathOf(id: string): string {
  const names: string[] = [];
  let at: string | null = id;
  while (at && names.length < 20) {
    const c = collections().find((x) => x.id === at);
    if (!c) break;
    names.unshift(c.name);
    at = c.parent ?? null;
  }
  return names.join(" / ");
}

export async function createCollection(name: string, parent: string | null = null): Promise<void> {
  await bus("workspace.create_collection", { name, parent });
}

/** Rename a folder; returns the way back. */
export async function renameCollection(c: Collection, name: string): Promise<() => Promise<void>> {
  const to = async (n: string): Promise<void> => {
    await bus("workspace.rename_collection", { id: c.id, name: n });
  };
  await to(name);
  return () => to(c.name);
}

/** Move a folder into another (null: to the top); returns the way back, null when it is there already. */
export async function moveCollection(c: Collection, parent: string | null): Promise<(() => Promise<void>) | null> {
  return moved(c.parent ?? null, parent, async (p) => {
    await bus("workspace.move_collection", { id: c.id, parent: p });
  });
}

/** Papers that go together: into a folder, a new folder, or out of all folders. */
export interface FolderGroup {
  papers: string[];
  collection?: string;
  new?: { name: string; parent: string | null };
}

/** Apply groups, all or nothing; returns the way back. */
export async function applyFolders(groups: FolderGroup[]): Promise<() => Promise<void>> {
  const done = await bus("workspace.apply_folders", { groups });
  return async () => {
    await bus("workspace.undo_folders", done);
  };
}

/** Take several papers out of the library; returns the way back. */
export async function removePapers(ids: string[]): Promise<() => Promise<void>> {
  await bus("workspace.remove_papers", { ids });
  return async () => {
    await bus("workspace.restore_papers", { ids });
  };
}

/** Delete a collection after the user confirms (the policy asks for approval). */
export async function deleteCollection(c: Collection, confirm: (message: string) => Promise<boolean>): Promise<void> {
  try {
    await bus("workspace.delete_collection", { id: c.id });
  } catch (e) {
    if (!(e instanceof BusError) || e.error.code !== "needs_approval") throw e;
    const rule = e.error.rule;
    if (!(await confirm(c.name))) return;
    await bus("workspace.delete_collection", { id: c.id }, { approved: [rule] });
  }
  if (filter().collection === c.id) setFilter({ collection: c.parent ?? null, unfiled: !c.parent });
}

/** Give a paper its tags; returns the way back. */
export async function setPaperTags(p: Paper, text: string): Promise<(() => Promise<void>) | null> {
  if (sameTags(p.tags ?? [], text)) return null;
  const to = async (tags: string[]): Promise<void> => {
    await bus("workspace.set_tags", { paper: p.id, tags });
  };
  await to(text.split(","));
  return () => to(p.tags ?? []);
}
