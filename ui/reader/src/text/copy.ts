// Copying, everywhere in the app: each copy says "Copied" or "Could not copy".

import { showToast, t, writeText } from "@quodpaper/kit";

import { type Says, copySays } from "./copy-says";

/** Say how a copy went (`write` is called at once: WebKit wants it in the click). */
export function copying(write: () => Promise<unknown>, done: string | (() => Says) = t("text.copied")): void {
  void copySays(write, { done, failed: t("intel.copy_failed") }, showToast);
}

/** Copy a text and say so. */
export const copyText = (text: string, done?: string): void => copying(() => writeText(text), done);
