// What the Library's top bar does (design language §17.20): shared by the bar, the command palette
// and the Library itself.

import { showToast, t } from "@quodpaper/kit";
import { createSignal } from "solid-js";

import { bus, pickFolder } from "../host";

/** The sheet that imports from Zotero is open (drawn by the Library). */
export const [zoteroOpen, setZoteroOpen] = createSignal(false);

/** The library, or the papers chosen, written to a folder as files (plan C10). */
export async function exportLibrary(ids?: string[]): Promise<void> {
  const folder = await pickFolder(t("export_files.choose"));
  if (!folder) return;
  showToast(t("export_files.writing"));
  const r = await bus("publishing.export_library", ids ? { folder, papers: ids } : { folder });
  showToast(t("export_files.done", { n: r.papers, folder: r.folder }));
}

/** Ctrl+F in the Library: the search of what is shown there (the list, the map, the highlights). */
export function focusLibrarySearch(): void {
  const seen = [...document.querySelectorAll<HTMLInputElement>('.library-view input[type="search"]')].find((e) => e.checkVisibility());
  seen?.focus();
  seen?.select();
}
