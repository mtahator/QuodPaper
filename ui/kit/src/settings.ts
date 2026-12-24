// Interface settings shared by every app (guideline §2 density, §4 text size). Per-viewer
// conveniences, so they live in browser storage; the app works the same without it.
import { kept, oneOf } from "./kept";
import { primary } from "./keymap";

import { createSignal } from "solid-js";

export type Density = "comfortable" | "compact";
export const TEXT_SIZES = [90, 100, 110, 125, 150] as const;
export type TextSize = (typeof TEXT_SIZES)[number];

const DENSITY = kept<Density>("ep.density", "comfortable", oneOf(["compact", "comfortable"]));
const TEXT_SIZE = kept<TextSize>("ep.text-size", 100, oneOf(TEXT_SIZES));
const SEND_KEY = kept<SendKey>("ep.send-key", "enter", oneOf(["enter", "ctrl-enter"]));

const [density, setDensitySignal] = createSignal<Density>(DENSITY.read());
const [textSize, setTextSizeSignal] = createSignal<TextSize>(TEXT_SIZE.read());

export { density, textSize };

export function setDensity(d: Density): void {
  document.documentElement.dataset.density = d;
  setDensitySignal(d);
  DENSITY.write(d);
}

export function setTextSize(s: TextSize): void {
  // Every text size token is in rem, so one root size scales the whole interface's text.
  document.documentElement.style.fontSize = `${s}%`;
  setTextSizeSignal(s);
  TEXT_SIZE.write(s);
}

/** Which keys send a message to the assistant (design §17.18): Enter (Shift+Enter or Ctrl+Enter
 *  for a new line), or Ctrl+Enter (Enter for a new line). */
export type SendKey = "enter" | "ctrl-enter";
const [sendKey, setSendKeySignal] = createSignal<SendKey>(SEND_KEY.read());
export { sendKey };

export function setSendKey(k: SendKey): void {
  setSendKeySignal(k);
  SEND_KEY.write(k);
}

/** Whether a key press in a message box sends it, following the setting; never while an input
 *  method is composing. */
export function sends(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; isComposing?: boolean }): boolean {
  if (e.key !== "Enter" || e.isComposing) return false;
  const mod = primary(e);
  return sendKey() === "enter" ? !mod && !e.shiftKey : mod;
}

/** Apply the remembered settings at start-up. */
export function applySettings(): void {
  setDensity(density());
  setTextSize(textSize());
}
