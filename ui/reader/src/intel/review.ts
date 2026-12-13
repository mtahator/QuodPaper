// The language model checks the paper's citation links after preparation (plan 2026-12-12 A6):
// Settings → Assistant → "Check links with the language model", on by default when a model is
// there. It runs in the background lane and gives way to a person; what it changes is kept by the
// Document engine as link overrides, shown with a sparkles mark, Why and Undo.

import type { BlobRef, LinkOverride } from "@electropaper/bindings";
import { createSignal } from "solid-js";

import { canExplain } from "../assistant/explain";
import { bus, onBusEvent } from "../host";
import { forgetLinks } from "./state";

const KEY = "ep.check-links";
const read = (): boolean => {
  try {
    return globalThis.localStorage?.getItem(KEY) !== "off";
  } catch {
    return true;
  }
};
const [on, setOnSignal] = createSignal(read());
export { on as checkLinksOn };

export function setCheckLinksOn(v: boolean): void {
  setOnSignal(v);
  try {
    globalThis.localStorage?.setItem(KEY, v ? "on" : "off");
  } catch {
    // For this session.
  }
}

/** Files reviewed in this session (the engine keeps the results; asking again is not needed). */
const reviewed = new Set<string>();

/** Review a file's links, once per session unless asked again. */
export async function reviewLinks(file: BlobRef, again = false): Promise<void> {
  if (!again && reviewed.has(file.hash)) return;
  reviewed.add(file.hash);
  const r = await bus("understanding.review_links", { file, background: !again }).catch(() => null);
  if (r && r.changed + r.added + r.unsure > 0) forgetLinks(file.hash);
}

/** Undo one correction: the link is as the rules found it again. */
export async function undoOverride(file: BlobRef, id: string): Promise<void> {
  await bus("document.clear_link_override", { file, id });
  forgetLinks(file.hash);
}

/** The corrections of a file, for the card's "Why". */
export function overridesOf(file: BlobRef): Promise<LinkOverride[]> {
  return bus("document.link_overrides", { file }).catch(() => [] as LinkOverride[]);
}

void onBusEvent("document.prepared", (e) => {
  const p = e.data as { file: BlobRef };
  if (on() && canExplain()) void reviewLinks(p.file);
}).catch(() => {});
