// New versions in the window: looking for one at most once a day (or when asked), and handing the
// app over to it. The host does the work (`update.rs`); nothing is installed without a click.

import { kept, showToast, t } from "@quodpaper/kit";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createSignal } from "solid-js";

import { openExternal } from "../host";
import { flushAll } from "../notes/state";
import { openSettings } from "../shell/settings-page";
import { DAY, LATER, type Later, type Problem, type Update, due, isLater, problemOf, tells } from "./schedule";

const number = (v: unknown): boolean => typeof v === "number";
const AUTOMATIC = kept("ep.updates", true, (v) => typeof v === "boolean");
const LOOKED = kept("ep.updates-looked", 0, number);
const PUT_OFF = kept<Later | null>("ep.updates-later", null, isLater);
const RAN = kept("ep.updates-ran", "", (v) => typeof v === "string");

export type Phase = "idle" | "looking" | "current" | "found" | "downloading" | "installing";

const [version, setVersion] = createSignal("");
const [automatic, setAutomaticSignal] = createSignal(AUTOMATIC.read());
const [phase, setPhase] = createSignal<Phase>("idle");
const [update, setUpdate] = createSignal<Update | null>(null);
const [received, setReceived] = createSignal(0);
const [problem, setProblem] = createSignal<Problem | null>(null);
/** The notice is on the screen: found without being asked, and not put off. */
const [noticed, setNoticed] = createSignal(false);
export { automatic, noticed, phase, problem, received, update, version };

export function setAutomatic(on: boolean): void {
  setAutomaticSignal(on);
  AUTOMATIC.write(on);
}

const kindOf = (e: unknown): string | undefined => (typeof e === "object" && e !== null ? (e as { kind?: string }).kind : undefined);
const busy = (): boolean => phase() === "looking" || phase() === "downloading" || phase() === "installing";

/** Look for a newer version. By itself it says nothing when there is none or when nobody answers. */
export async function look(byItself = false): Promise<void> {
  if (busy()) return;
  const before = phase();
  setProblem(null);
  setPhase("looking");
  try {
    const found = await invoke<Update | null>("update_check", { automatic: byItself });
    LOOKED.write(Date.now());
    setUpdate(found);
    setPhase(found ? "found" : byItself ? "idle" : "current");
    if (found && byItself && tells(found.version, PUT_OFF.read(), Date.now())) setNoticed(true);
  } catch (e) {
    setPhase(before === "found" ? "found" : "idle");
    if (!byItself) setProblem(problemOf(kindOf(e)));
  }
}

/** Download it, install it and start again; or open its page where the app cannot do that. */
export async function install(): Promise<void> {
  const u = update();
  if (!u || busy()) return;
  if (!u.installs) return openPage();
  setProblem(null);
  setReceived(0);
  setPhase("downloading");
  try {
    // What was typed last is kept before the app closes.
    await flushAll();
    await invoke("update_install", { version: u.version });
    setPhase("installing");
  } catch (e) {
    setPhase("found");
    if ((e as { message?: string }).message !== "stopped") setProblem(problemOf(kindOf(e)));
  }
}

export const stopInstall = (): Promise<void> => invoke("stop_download", { id: "update" });

export async function openPage(): Promise<void> {
  const u = update();
  if (u) await openExternal(u.page);
}

/** Not now: the same version is not said again for a week. Settings → About still has it. */
export function putOff(): void {
  const u = update();
  if (u) PUT_OFF.write({ version: u.version, until: Date.now() + LATER });
  setNoticed(false);
}

export function whatIsNew(): void {
  setNoticed(false);
  openSettings("about");
}

/** From the start of the app: which version this is, said once after an update, and the daily look.
 *  `ready`: nothing else asks for the person's attention (the first-run setup). */
export function startUpdates(ready: () => boolean): () => void {
  void getVersion()
    .then((v) => {
      setVersion(v);
      const before = RAN.read();
      RAN.write(v);
      if (before && before !== v) showToast(t("updates.now", { version: v }), { label: t("updates.whats_new"), run: whatIsNew }, 10_000);
    })
    .catch(() => {});
  const off = listen<{ id: string; received: number; total: number }>("model-progress", ({ payload: p }) => {
    if (p.id !== "update" || phase() !== "downloading") return;
    setReceived(p.received);
    if (p.total > 0 && p.received >= p.total) setPhase("installing");
  });
  const daily = (): void => {
    if (automatic() && ready() && due(LOOKED.read(), Date.now())) void look(true);
  };
  // After the first papers are on the screen; then now and then, for an app that stays open.
  const first = setTimeout(daily, 5000);
  const later = setInterval(daily, DAY / 24);
  return () => {
    clearTimeout(first);
    clearInterval(later);
    void off.then((f) => f()).catch(() => {});
  };
}
