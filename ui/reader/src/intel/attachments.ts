// Supplementary files of papers (plan 2026-12-12 C7): kept here for the library and the viewer,
// refreshed when the Workspace engine says they changed.

import type { Attachment, BlobRef } from "@electropaper/bindings";
import { open } from "@tauri-apps/plugin-dialog";
import { createSignal } from "solid-js";

import { bus, onBusEvent } from "../host";

const [all, setAll] = createSignal<Attachment[]>([]);

/** Every attached file of the library. */
export const attachments = all;

export async function refreshAttachments(): Promise<void> {
  setAll(await bus("workspace.attachments", {}).catch(() => []));
}

void onBusEvent("workspace.attachments_changed", () => void refreshAttachments()).catch(() => {});
void onBusEvent("workspace.opened", () => void refreshAttachments()).catch(() => {});

/** The files attached to a paper. */
export function attachmentsOf(paper: string): Attachment[] {
  return all().filter((a) => a.paper === paper);
}

/** Papers of the library that are another paper's SI PDF (listed under that paper). */
export function supplementPapers(): Set<string> {
  return new Set(all().flatMap((a) => (a.as_paper ? [a.as_paper] : [])));
}

/** Ask for files and attach them to a paper. Returns how many were attached. */
export async function attachFiles(paper: string, title: string): Promise<number> {
  const picked = await open({ title, multiple: true, directory: false, filters: [{ name: "PDF, CSV, TSV", extensions: ["pdf", "csv", "tsv", "tab", "txt"] }] });
  const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
  let n = 0;
  for (const path of paths) {
    await bus("workspace.attach", { paper, path });
    n += 1;
  }
  await refreshAttachments();
  return n;
}

export async function detach(paper: string, file: BlobRef): Promise<void> {
  await bus("workspace.detach", { paper, file });
  await refreshAttachments();
}

/** The sheet open beside the paper. */
export const [sheetOpen, setSheetOpen] = createSignal<Attachment | null>(null);

/** Open an attached file: a sheet beside the paper; an SI PDF (at `label`) is opened by the app. */
export const supplements = {
  open: (a: Attachment, _label: string | null): void => {
    if (a.kind !== "pdf") setSheetOpen(a);
  },
};
