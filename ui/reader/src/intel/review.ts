// The language model checks the paper's citation links after preparation (plan 2026-12-12 A6):
// Settings → Assistant → "Check links with the language model", on by default when a model is
// there. It runs in the background lane and gives way to a person; what it changes is kept by the
// Document engine as link overrides, shown with a sparkles mark, Why and Undo.

import type { BlobRef } from "@quodpaper/bindings";
import { AS_TEXT, kept, oneOf } from "@quodpaper/kit";
import { createEffect, createRoot, createSignal } from "solid-js";

import { canExplain } from "../assistant/explain";
import { bus, cancelCall, onBusEvent } from "../host";
import { openPapers } from "../shell/session";
import { onceEach } from "./once";
import { forgetLinks } from "./state";

const KEPT = kept<"on" | "off">("ep.check-links", "on", oneOf(["on", "off"]), AS_TEXT);
const [on, setOnSignal] = createSignal(KEPT.read() !== "off");
export { on as checkLinksOn };

export function setCheckLinksOn(v: boolean): void {
  setOnSignal(v);
  KEPT.write(v ? "on" : "off");
}

const files = new Map<string, BlobRef>();
const reviews = onceEach(async (hash, id, again) => {
  const file = files.get(hash);
  if (!file) return;
  try {
    const r = await bus("understanding.review_links", { file, background: !again, again }, { id });
    if (r.changed + r.added + r.unsure > 0) forgetLinks(hash);
  } catch (e) {
    // What was found before it stopped is kept, and shows.
    forgetLinks(hash);
    throw e;
  }
}, cancelCall);

/** Review a file's links, once per session unless asked again (the engine keeps the results). */
export function reviewLinks(file: BlobRef, again = false): Promise<void> {
  files.set(file.hash, file);
  return reviews.start(file.hash, again);
}

// Nobody waits for the links of a paper that was left: the rest is checked when it is opened again.
createRoot(() => createEffect(() => reviews.open(openPapers().map((p) => p.file.hash))));

/** Undo one correction: the link is as the rules found it again. */
export async function undoOverride(file: BlobRef, id: string): Promise<void> {
  await bus("document.clear_link_override", { file, id });
  forgetLinks(file.hash);
}

void onBusEvent("document.prepared", (e) => {
  const p = e.data as { file: BlobRef };
  if (on() && canExplain("links")) void reviewLinks(p.file);
}).catch(() => {});
