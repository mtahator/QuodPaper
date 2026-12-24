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
