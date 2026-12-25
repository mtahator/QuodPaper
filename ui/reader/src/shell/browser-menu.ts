// The browser's own menu (Back, Reload, Save as…) has no place in the app: on Linux it opened over the
// first-run setup, and Reload there begins it anew. It stays where it helps: in a field that takes
// text, and over selected words, for copying.

/** Whether a right click there may open the browser's own menu. */
export const keepsBrowserMenu = (target: Element | null, selected: string): boolean =>
  selected.trim() !== "" || !!target?.closest("input, textarea, [contenteditable='true'], .cm-content");

/** Keep the browser's menu shut elsewhere; returns what ends it. */
export function shutBrowserMenu(): () => void {
  const on = (e: MouseEvent): void => {
    if (!keepsBrowserMenu(e.target as Element | null, window.getSelection()?.toString() ?? "")) e.preventDefault();
  };
  document.addEventListener("contextmenu", on);
  return () => document.removeEventListener("contextmenu", on);
}
