// Ctrl+Z in a text field on Linux: the web view there has no key for undo in a field, so a word typed
// over a name could not be taken back. (Windows and macOS bring their own; the note editor too.)

type Press = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey" | "shiftKey">;

/** The edit command of a key pressed in a text field, if it is undo or redo. */
export function fieldEdit(e: Press, tagName: string | undefined): "undo" | "redo" | null {
  if (!e.ctrlKey || e.altKey || e.metaKey || (tagName !== "INPUT" && tagName !== "TEXTAREA")) return null;
  const key = e.key.toLowerCase();
  if (key === "z") return e.shiftKey ? "redo" : "undo";
  return key === "y" && !e.shiftKey ? "redo" : null;
}

const LINUX = typeof navigator !== "undefined" && /Linux/.test(navigator.userAgent ?? "") && !/Chrome/.test(navigator.userAgent ?? "");

/** Give the fields their undo on Linux; returns what ends it. */
export function undoInFields(linux = LINUX): () => void {
  if (!linux) return () => undefined;
  const on = (e: KeyboardEvent): void => {
    const edit = fieldEdit(e, (e.target as Element | null)?.tagName);
    if (!edit) return;
    e.preventDefault();
    document.execCommand(edit);
  };
  document.addEventListener("keydown", on, true);
  return () => document.removeEventListener("keydown", on, true);
}
