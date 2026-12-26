// The window frame's state (guideline §2): which side panels are open, focus mode, margin view,
// and the bridge that lets panels move the focused viewer. Per-viewer conveniences are kept in
// browser storage; the app works the same without it.

import { type Kept, kept } from "@quodpaper/kit/kept";
import { createSignal } from "solid-js";

export type LeftTab = "outline" | "thumbnails" | "find" | "bookmarks" | "annotations" | "references" | "connected" | "history";
export type RightTab = "notes" | "assistant";

/** Anything this app wrote itself under the key is taken as it is. */
const asWritten = <T>(key: string, fallback: T): Kept<T> => kept(key, fallback, () => true);
const LEFT = asWritten<LeftTab | null>("ep.left", "outline");
const RIGHT = asWritten<RightTab | null>("ep.right", null);
const LEFT_WIDTH = asWritten("ep.left-width", 280);
const RIGHT_WIDTH = asWritten("ep.right-width", 380);
/** The right panel never gets narrower: the chat has room for its tools (design language §2). */
export const RIGHT_LEAST = 320;
const MARGINS = asWritten<Record<string, boolean>>("ep.margin", {});

const [leftPanel, setLeft] = createSignal<LeftTab | null>(LEFT.read());
const [rightPanel, setRight] = createSignal<RightTab | null>(RIGHT.read());
const [leftWidth, setLeftW] = createSignal<number>(LEFT_WIDTH.read());
const [rightWidth, setRightW] = createSignal<number>(Math.max(RIGHT_LEAST, RIGHT_WIDTH.read()));
const [focusMode, setFocusMode] = createSignal(false);
const [margins, setMargins] = createSignal<Record<string, boolean>>(MARGINS.read());

/** The paper keeps at least this much room (design language §2); the tool rail stands beside it. */
const PAPER = 320;
const RAIL = 44;
const crowded = (): boolean =>
  leftPanel() !== null && rightPanel() !== null && window.innerWidth - RAIL - leftWidth() - rightWidth() < PAPER;

/** When both panels do not fit, the one not just opened gives way (it is not forgotten: what was
 *  chosen stays stored for a larger window). */
function makeRoom(opened: "left" | "right"): void {
  if (!crowded()) return;
  if (opened === "left") setRight(null);
  else setLeft(null);
}

window.addEventListener("resize", () => makeRoom("left"));
makeRoom("left");

export { focusMode, leftPanel, leftWidth, rightPanel, rightWidth, setFocusMode };

export function setLeftPanel(tab: LeftTab | null): void {
  setLeft(tab);
  LEFT.write(tab);
  makeRoom("left");
}

export function setRightPanel(tab: RightTab | null): void {
  setRight(tab);
  RIGHT.write(tab);
  makeRoom("right");
}

/** The button of a right panel: opens it, takes the place of the other one, or closes it. */
export function toggleRightPanel(tab: RightTab): void {
  setRightPanel(rightPanel() === tab ? null : tab);
}

export function setLeftWidth(w: number): void {
  setLeftW(w);
  LEFT_WIDTH.write(w);
}

export function setRightWidth(w: number): void {
  setRightW(w);
  RIGHT_WIDTH.write(w);
}

/** Margin view of sticky notes, remembered per paper (off by default). */
export function marginView(paper: string): boolean {
  return margins()[paper] ?? false;
}

export function toggleMarginView(paper: string): void {
  const next = { ...margins(), [paper]: !marginView(paper) };
  setMargins(next);
  MARGINS.write(next);
}

/** Go to a place in a paper's open view, flashing the passage (set by the shell). */
type Navigate = (paper: string, page: number, y: number, annotation?: string) => void;
let navigate: Navigate = () => {};

export function onNavigate(f: Navigate): void {
  navigate = f;
}

export function goToPlace(paper: string, page: number, y: number, annotation?: string): void {
  navigate(paper, page, y, annotation);
}

/** Go to a place in a paper, opening the paper first when it is closed (set by the shell): a
 *  pinned card goes back to where it was pinned from. */
let place: (paper: string, page: number, y: number) => void = () => {};
export function onOpenPlace(f: (paper: string, page: number, y: number) => void): void {
  place = f;
}
export function openPlace(paper: string, page: number, y: number): void {
  place(paper, page, y);
}

/** Bring the Assistant (chat) panel up (set by the shell): the history opens a chat there. */
let assistant: () => void = () => {};

export function onOpenAssistant(f: () => void): void {
  assistant = f;
}

export function openAssistant(): void {
  assistant();
}
