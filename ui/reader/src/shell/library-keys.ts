// What a key does on the Library. Free of the page, so it is tested alone.

export interface LibraryNow {
  /** Something lies over the Library (a dialog, the question, the map): its papers have no keys. */
  covered: boolean;
  /** Papers are being dragged. */
  dragging: boolean;
  /** How many papers are chosen. */
  chosen: number;
}

export type LibraryKey = "stop_drag" | "clear" | "all" | "remove";

export function libraryKey(e: { key: string; primary: boolean }, now: LibraryNow): LibraryKey | null {
  if (now.covered) return null;
  if (e.key === "Escape") return now.dragging ? "stop_drag" : now.chosen > 0 ? "clear" : null;
  if (e.primary && e.key.toLowerCase() === "a") return "all";
  return e.key === "Delete" && now.chosen > 0 ? "remove" : null;
}
