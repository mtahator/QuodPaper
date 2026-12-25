// The one place that writes to the clipboard (`scripts/check-tokens.mjs` refuses any other), so that every
// copy goes through `ui/reader/src/text/copy.ts` and says how it went.
//
// Copying what has to be asked for first. WebKit (macOS, Linux) lets a page write to the clipboard
// only in the moment of the click: the write starts at once and is given the answer as a promise.

/** Copy a text that is still to come. Call it in the click itself, not after an `await`. */
export function copyTextLater(text: Promise<string>): Promise<void> {
  return navigator.clipboard.write([new ClipboardItem({ "text/plain": text.then((s) => new Blob([s], { type: "text/plain" })) })]);
}

/** Copy a picture (PNG) that is still to come. Call it in the click itself, not after an `await`. */
export function copyPictureLater(png: Promise<Blob>): Promise<void> {
  return navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
}

/** Copy a text that is here. */
export function writeText(text: string): Promise<void> {
  return navigator.clipboard.writeText(text);
}

/** Copy a text with its form (italics) for the programs that take it, else the text alone. */
export async function writeRich(text: string, html: string): Promise<void> {
  try {
    await navigator.clipboard.write([new ClipboardItem({ "text/plain": new Blob([text], { type: "text/plain" }), "text/html": new Blob([html], { type: "text/html" }) })]);
  } catch {
    await writeText(text);
  }
}
