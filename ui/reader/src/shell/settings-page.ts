// Which page of Settings is open, and the ways that lead straight to a page: a button that says
// "Set up AI" opens the AI model page, not the page that was open last.

import { createSignal } from "solid-js";

import { setSettingsOpen } from "../intel/state";

export type Page = "llm" | "assistant" | "appearance" | "models" | "sources" | "packs";

const [settingsPage, setSettingsPage] = createSignal<Page>("llm");
export { setSettingsPage, settingsPage };

export function openSettings(page: Page): void {
  setSettingsPage(page);
  setSettingsOpen(true);
}

/** The first-run setup, opened again: at its start, or at the choice of an AI model. */
const [setupAt, setSetupAt] = createSignal<"welcome" | "ai" | null>(null);
/** The guide to the first AI model (SetupGuide.tsx). */
const [guideOpen, setGuideOpen] = createSignal(false);
export { guideOpen, setGuideOpen, setSetupAt, setupAt };
