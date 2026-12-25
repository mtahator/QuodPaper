// Model downloads in the window: what can be downloaded, the queue (`queue.ts`) and the host's
// commands (docs/design/first-run-setup.md, "Downloads").

import { type MessageKey, t } from "@quodpaper/kit";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createSignal } from "solid-js";

import { addModelFolder, searchModels } from "../assistant/explain";
import { models, refreshModels } from "../intel/state";
import { type Download, type Spec, createQueue, ggufName } from "./queue";

const [downloads, setDownloads] = createSignal<Download[]>([]);
/** Where the app keeps the language models it downloaded. */
const [ownFolder, setOwnFolder] = createSignal("");
/** The dialog with the downloads (opened from the status line). */
export const [downloadsOpen, setDownloadsOpen] = createSignal(false);
export { downloads, ownFolder };

const queue = createQueue({
  stop: (id) => invoke("stop_download", { id }),
  discard: (id) => invoke("discard_download", { id }),
  changed: setDownloads,
});
export const { stop: stopDownload, resume: resumeDownload } = queue;

let pageModelReady: () => void = () => {};
/** What to do when a page model became ready (open papers are prepared again). */
export function onPageModelReady(f: () => void): void {
  pageModelReady = f;
}

const pageSpec = (id: string): Spec => ({
  id,
  label: t(`model.${id}` as MessageKey),
  total: models().filter((m) => m.group === id).reduce((a, m) => a + m.size, 0),
  run: async () => {
    await invoke("fetch_model", { id });
    await refreshModels();
    pageModelReady();
  },
});

const llm = (call: () => Promise<string>) => async (): Promise<void> => {
  await addModelFolder(await call());
  await searchModels();
};
const offeredSpec = (id: string, label: string, total: number): Spec => ({ id, label, total, run: llm(() => invoke<string>("fetch_llm", { id })) });
const linkSpec = (url: string, total: number): Spec => {
  const name = ggufName(url) ?? url;
  return { id: `link:${name}`, label: name, total, run: llm(() => invoke<string>("fetch_llm_url", { url })) };
};

/** Download a page model, one of the offered language models, or a model from a link; resolves
 *  when it ends, with whether it is complete. */
export const fetchModel = (id: string): Promise<boolean> => queue.add(pageSpec(id));
export const fetchOffered = (id: string, name: string, size: number): Promise<boolean> => queue.add(offeredSpec(id, name, size));
export const fetchLink = (url: string): Promise<boolean> => queue.add(linkSpec(url, 0));

interface Unfinished {
  id: string;
  name: string | null;
  url?: string;
  received: number;
  total: number;
}

let looking: Promise<void> | null = null;
/** Look for downloads an earlier run did not complete (lists shown together ask once). */
export function lookForUnfinished(): Promise<void> {
  looking ??= askUnfinished().finally(() => (looking = null));
  return looking;
}

async function askUnfinished(): Promise<void> {
  try {
    const r = await invoke<{ folder: string; unfinished: Unfinished[] }>("unfinished_downloads");
    setOwnFolder(r.folder);
    queue.found(
      r.unfinished.map((u) => {
        const spec = u.url ? linkSpec(u.url, u.total) : u.name ? offeredSpec(u.id, u.name, u.total) : pageSpec(u.id);
        return { ...spec, total: u.total, received: u.received };
      }),
    );
  } catch {
    // The list is a convenience; asking for the model again goes on from what is there.
  }
}

/** Stop a download and delete what it left. */
export async function discardDownload(id: string): Promise<void> {
  await queue.discard(id);
}

/** Delete a language model from the app's own folder. */
export async function removeLlm(file: string): Promise<void> {
  await invoke("remove_llm", { file });
  await searchModels();
}

void listen<{ id: string; received: number; total: number }>("model-progress", (e) => queue.progress(e.payload.id, e.payload.received, e.payload.total)).catch(() => {});
