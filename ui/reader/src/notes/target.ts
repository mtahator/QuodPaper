// What the writing buttons act on (design `docs/design/notes-writing.md` §10): the notebook, or the
// cell of a table that is being written; and the cards they open.

import { EditorView } from "@codemirror/view";
import { type Anchor, kept } from "@quodpaper/kit";
import { createSignal } from "solid-js";

import { type Now, nowAt, plainWords } from "./format";

interface Seen extends Now {
  view: EditorView;
  /** In a cell of a table: words only. */
  cell: boolean;
}

const [target, setTarget] = createSignal<Seen | null>(null);
export { target };

const look = (view: EditorView): void => void setTarget({ view, cell: view.state.facet(plainWords), ...nowAt(view.state) });

/** Tells the buttons where the cursor is and what the words there are. */
export const watched = EditorView.updateListener.of((u) => {
  if (u.view.hasFocus ? u.focusChanged || u.selectionSet || u.docChanged || u.transactions.some((tr) => tr.effects.length > 0) : target()?.view === u.view && u.docChanged) look(u.view);
});
/** An editor that goes away is no target any more. */
export const unwatch = (view: EditorView): void => void setTarget((s) => (s?.view === view ? null : s));

const signs = kept("ep.notes-signs", false, (v) => typeof v === "boolean");
const [showsSigns, setShown] = createSignal(signs.read());
export { showsSigns };
export function showSigns(on: boolean): void {
  signs.write(on);
  setShown(on);
}

/** The card that is open over the notes. */
export type Card =
  | { kind: "formula"; view: EditorView; at: Anchor; /** Where it stands, and its text (none: a new one). */ from: number; old: string; latex: string; own: boolean }
  | { kind: "link"; view: EditorView; at: Anchor; from: number; old: string; words: string; address: string }
  | { kind: "table"; view: EditorView; at: Anchor };
export const [card, setCard] = createSignal<Card | null>(null);

/** Open the card of the formula that stands from here to there. */
export function openFormula(view: EditorView, from: number, to: number, at: Anchor): void {
  const old = view.state.sliceDoc(from, to);
  const own = old.startsWith("$$");
  setCard({ kind: "formula", view, at, from, old, latex: old.slice(own ? 2 : 1, own ? -2 : -1).trim(), own });
}
