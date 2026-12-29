// Enhancing the equations of a paper: one piece of code behind the button in Contents, the card of
// an equation, and the message after copying. It lives apart from what shows it, so closing the
// paper or the panel loses nothing.

import type { BlobRef, Equation, KnownEquation } from "@quodpaper/bindings";
import { t } from "@quodpaper/kit";
import { createSignal } from "solid-js";
import { createStore } from "solid-js/store";

import { equationsNow, languageModels, takeOffered } from "../assistant/explain";
import { bus, cancelCall, onBusEvent } from "../host";
import { failureOf } from "../shell/engine-call";
import { equationModel } from "../shell/where-models";
import { enhanceAll, tokensFor } from "./enhance-plan";
import { peek } from "./state";

/** The model that would look: the chosen one, or the one that is offered. Null when there is none. */
export const looker = (): ReturnType<typeof equationModel> => equationModel(languageModels() ?? null);
/** It passed the check, or is tried first once the person says yes. */
export const looksWell = (): boolean => equationsNow().is === "suitable" || equationsNow().is === "offered";
/** It did not pass the check: it works on a press only, with a warning beside the button. */
export const looksWeak = (): boolean => equationsNow().is === "mistakes" || equationsNow().is === "slow";

// ---- consent, once for a paper and a service ------------------------------------------------------

const agreed = new Set<string>();
const consentKey = (paper: string): string => `${paper} ${looker()?.server.id ?? ""}`;
export const hasAgreed = (paper: string): boolean => agreed.has(consentKey(paper));
export const agree = (paper: string): void => void agreed.add(consentKey(paper));

// ---- what is known ----------------------------------------------------------------------------------

const [known, setKnown] = createStore<Record<string, KnownEquation[] | undefined>>({});
export const knownOf = (file: BlobRef): readonly KnownEquation[] | undefined => known[file.hash];
const files = new Map<string, BlobRef>();

/** Ask what is known of the equations of a file; from then on it is kept up to date. */
export async function learnEquations(file: BlobRef): Promise<readonly KnownEquation[]> {
  files.set(file.hash, file);
  const { equations } = await bus("document.known_equations", { file });
  setKnown(file.hash, equations);
  return equations;
}

/** Who shows one equation, by `<file> <object>`. */
const watching = new Map<string, Set<() => void>>();
/** Call `f` when the state of this equation changed; the answer ends it. */
export function onEnhanced(file: BlobRef, object: string, f: () => void): () => void {
  const key = `${file.hash} ${object}`;
  const all = watching.get(key) ?? new Set();
  watching.set(key, all.add(f));
  return () => void (all.delete(f), all.size === 0 && watching.get(key) === all && watching.delete(key));
}

const due = new Map<string, number>();
void onBusEvent("document.equation_checked", (e) => {
  const { file: hash, object } = e.data as { file: string; object: string };
  for (const f of [...(watching.get(`${hash} ${object}`) ?? [])]) f();
  const file = files.get(hash);
  if (!file || due.has(hash)) return;
  due.set(
    hash,
    window.setTimeout(() => {
      due.delete(hash);
      void learnEquations(file).catch(() => undefined);
    }, 300),
  );
}).catch(() => {});

/** Keep the person's word that this LaTeX is the printed formula, or take it back (`latex`: null). */
export async function confirmLatex(file: BlobRef, e: Equation, latex: string | null): Promise<Equation> {
  const now = await bus("document.confirm_equation", { file, object: { page: e.page, id: e.object.id }, latex });
  void learnEquations(file).catch(() => undefined);
  return now;
}

// ---- one equation -------------------------------------------------------------------------------------

/** Have the model look at one equation; the person agreed. */
export const lookAt = (file: BlobRef, page: number, object: string, id: string): Promise<Equation> =>
  bus("document.correct_equation", { file, object: { page, id: object }, consent: true }, { id });

const KEPT = "kept offline";

/** A fault in words of the app. */
export function saidOf(e: unknown): string {
  const f = failureOf(e);
  if (f.kind === "remote_not_allowed") return t("intel.latex_offline");
  if (f.kind === "paper_limit") return t("enhance.paper_full");
  return t("intel.latex_failed", { reason: f.message });
}

// ---- many -------------------------------------------------------------------------------------------------

export interface Run {
  /** Where it was started: there it asks. */
  from: "list" | "card";
  /** The one equation of a card. */
  only: string | null;
  step: "reading" | "asking" | "trying" | "looking";
  done: number;
  of: number;
  /** What is asked for: about how many tokens. */
  tokens?: number;
}
const [runs, setRuns] = createStore<Record<string, Run | undefined>>({});
const [ends, setEnds] = createStore<Record<string, string | undefined>>({});
export const runOf = (file: BlobRef): Run | undefined => runs[file.hash];
/** Why the last run ended before its end. */
export const endOf = (file: BlobRef): string | undefined => ends[file.hash];

interface Work {
  stopped: boolean;
  call: string | null;
  answer: ((yes: boolean) => void) | null;
}
const working = new Map<string, Work>();

/** One equation. */
export interface Which {
  object: string;
  page: number;
}

/** What is known of these: most are listed; one the list of the paper leaves out is asked for. */
async function knownNow(file: BlobRef, which: readonly Which[]): Promise<KnownEquation[]> {
  const listed = new Map((await learnEquations(file)).map((k) => [k.object, k]));
  return Promise.all(
    which.map(async ({ object, page }) => {
      const k = listed.get(object);
      if (k) return k;
      const e = await bus("document.equation", { file, object: { page, id: object } });
      return { object, page, read: true, latex: e.latex ?? null, check: e.check ?? "compare", looked_by: e.looked_by ?? null, to_pick: false, likely: e.likely ?? false, half_looked: e.half_looked ?? false, edited: e.edited ?? false, confirmed: e.confirmed ?? false, mentions: 0 };
    }),
  );
}

/** Kept offline: no picture of it goes to a service, so nothing is asked. */
const keptHere = async (paper: string): Promise<boolean> => !looker()?.server.on_this_computer && (await bus("knowledge.sensitivity", { papers: [paper] })).local_only;

/** Enhance these equations of a paper, or go on with what is left of them. One run for a paper. */
export async function enhance(paper: string, file: BlobRef, which: readonly Which[], from: Run["from"] = "list"): Promise<"done" | "stopped" | "refused" | "failed"> {
  if (working.has(file.hash)) return "refused";
  const w: Work = { stopped: false, call: null, answer: null };
  working.set(file.hash, w);
  setEnds(file.hash, undefined);
  const only = from === "card" ? (which[0]?.object ?? null) : null;
  const say = (r: Omit<Run, "from" | "only"> | undefined): void => setRuns(file.hash, r && { ...r, from, only });
  const calling = async <T>(f: (id: string) => Promise<T>): Promise<T> => {
    w.call = crypto.randomUUID();
    try {
      return await f(w.call);
    } finally {
      w.call = null;
    }
  };
  try {
    return await enhanceAll({
      read: (k) => calling((id) => bus("document.equation", { file, object: { page: k.page, id: k.object } }, { id })).then(() => undefined),
      known: () => knownNow(file, which),
      ask: async (open) => {
        const n = open.length;
        if (!looker()) return false;
        if (await keptHere(paper)) throw new Error(KEPT);
        const first = !!looker()?.offered;
        if (hasAgreed(paper) && !first) return true;
        // A question nobody sees would hold up the paper.
        if (from === "card" && !peek()) return false;
        say({ step: "asking", done: 0, of: n, tokens: tokensFor(open) });
        const yes = await new Promise<boolean>((ok) => (w.answer = ok));
        w.answer = null;
        if (!yes) return false;
        agree(paper);
        if (first) say({ step: "trying", done: 0, of: n });
        // Not good enough: the list and the card say so, and nothing more is sent.
        return takeOffered();
      },
      look: (k) => calling((id) => lookAt(file, k.page, k.object, id)).then(() => undefined),
      stopped: () => w.stopped,
      at: (step, done, of) => say({ step, done, of }),
      ends: (e) => ["remote_not_allowed", "paper_limit", "not_drawn"].includes(failureOf(e).kind),
    });
  } catch (e) {
    setEnds(file.hash, e instanceof Error && e.message === KEPT ? t("intel.latex_offline") : equationsNow().is === "fault" ? failureOf(e).message : saidOf(e));
    return "failed";
  } finally {
    working.delete(file.hash);
    say(undefined);
    void learnEquations(file).catch(() => undefined);
  }
}

/** The card was closed: its open question is a no. */
export const cardClosed = (file: BlobRef): void => {
  const r = runOf(file);
  if (r?.from === "card" && r.step === "asking") answerEnhance(file, false);
};

export const answerEnhance = (file: BlobRef, yes: boolean): void => working.get(file.hash)?.answer?.(yes);

export function stopEnhance(file: BlobRef): void {
  const w = working.get(file.hash);
  if (!w) return;
  w.stopped = true;
  w.answer?.(false);
  if (w.call) void cancelCall(w.call);
}

/** Contents → Equations is unfolded (the line in the AI outline leads there). */
export const [equationsOpen, setEquationsOpen] = createSignal(false);
