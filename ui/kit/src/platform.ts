// What differs between a Mac and the other systems in the interface, in one place
// (docs/design/macos-2026-12-24.md §5): the keys, how they are written, and one word. Everywhere else
// keys are written as on Windows ("Ctrl+Shift+O"). Pure; `mac` is given in tests.

/** Whether this is a Mac. */
export const IS_MAC: boolean = typeof navigator !== "undefined" && /Macintosh|Mac OS X/.test(navigator.userAgent ?? "");

/** Keys that macOS keeps for itself: ⌘H hides the app. */
const TAKEN: Record<string, string> = { "ctrl+h": "Ctrl+Shift+H" };

/** Where Tab goes inside a dialog of `count` controls from the control `at` (a half: from between two; -1: from none
 *  of them), null when the system's own Tab does it. At the ends it goes round. A Mac's own Tab passes over buttons and
 *  links unless its owner asked for them in the system settings, so there every step is taken here. */
export function tabTo(at: number, count: number, back: boolean, mac = IS_MAC): number | null {
  const [first, last] = [0, count - 1];
  if (at < 0 || at === (back ? first : last)) return back ? last : first;
  if (!mac) return null;
  const to = back ? Math.ceil(at) - 1 : Math.floor(at) + 1;
  return to < first ? last : to > last ? first : to;
}

/** The keys of a shortcut on this system: another one where the system keeps it. */
export function keysHere(keys: string, mac = IS_MAC): string {
  return (mac && TAKEN[keys.toLowerCase()]) || keys;
}

// In Apple's order.
const SIGNS: [string, string][] = [
  ["control", "⌃"],
  ["alt", "⌥"],
  ["shift", "⇧"],
  ["ctrl", "⌘"],
];

/** The keys of a shortcut one by one, as they are written on this system. */
export function keyParts(keys: string, mac = IS_MAC): string[] {
  const parts = keysHere(keys, mac).split("+");
  if (!mac) return parts;
  const held = parts.slice(0, -1).map((p) => p.toLowerCase());
  const key = parts.at(-1) ?? "";
  // ⌘Tab changes the app: the next tab is ⌃Tab.
  if (key.toLowerCase() === "tab" && held.includes("ctrl")) return ["⌃", ...(held.includes("shift") ? ["⇧"] : []), key];
  return [...SIGNS.filter(([name]) => held.includes(name)).map(([, sign]) => sign), key];
}

/** A shortcut as it is written on this system: "Ctrl+Shift+O", on a Mac "⇧⌘O". */
export function shortcut(keys: string, mac = IS_MAC): string {
  return keyParts(keys, mac).join(mac ? "" : "+");
}

/** A tooltip: what it does, and its keys. */
export function tip(label: string, keys?: string): string {
  return keys ? `${label} (${shortcut(keys)})` : label;
}

/** A text of the interface in this system's words: its keys, and "GPU" on a Mac, which has no
 *  graphics card. */
export function wording(text: string, mac = IS_MAC): string {
  if (!mac) return text;
  return text
    .replace(/(?:(?:Ctrl|Alt|Shift)\+)+(?:[A-Z][a-z]+|[^\s])/g, (k) => shortcut(k, true))
    .replace(/\b(a|A) graphics card/g, "$1 GPU")
    .replace(/graphics card/g, "GPU");
}
