// What services used for each paper, and the question when a paper reaches its limit
// (engines/inference/CONTRACT.md, *A limit for each paper*). The engine counts and waits; this
// shows its numbers and brings back the answer.

import type { PaperUse } from "@quodpaper/bindings";
import { t } from "@quodpaper/kit";
import { createSignal } from "solid-js";

import { bus, onBusEvent } from "../host";
import { tokens } from "./where-models";

const [use, setUse] = createSignal<ReadonlyMap<string, PaperUse>>(new Map());
const keep = (all: readonly PaperUse[]): void => {
  setUse(new Map([...use(), ...all.map((u) => [u.paper, u] as const)]));
};

/** What was used for a paper; undefined until it was asked. */
export const paperUse = (paper: string): PaperUse | undefined => use().get(paper);
export const askPaperUse = (paper: string): Promise<void> => bus("inference.paper_use", { papers: [paper] }).then(keep, () => undefined);

/** *42k of 100k tokens used*; *about* when a service did not say how many. */
export function usedLine(u: PaperUse): string {
  const n = tokens(u.tokens);
  if (u.limit === 0) return t(u.about ? "limit.used_free_about" : "limit.used_free", { n });
  return t(u.about ? "limit.used_about" : "limit.used", { n, limit: tokens(u.limit) });
}

export interface LimitQuestion {
  id: string;
  papers: string[];
  limit: number;
}
const [questions, setQuestions] = createSignal<readonly LimitQuestion[]>([]);
/** The question to show now; the others wait behind it. */
export const limitQuestion = (): LimitQuestion | null => questions()[0] ?? null;

export function answerLimit(q: LimitQuestion, yes: boolean): void {
  setQuestions(questions().filter((x) => x.id !== q.id));
  void bus("inference.paper_go_on", { id: q.id, yes }).catch(() => undefined);
}

/** Listen, then tell the engine that a window is here that can ask. */
export async function startPaperUse(): Promise<void> {
  await onBusEvent("inference.paper_used", (e) => keep([e.data as PaperUse]));
  await onBusEvent("inference.paper_limit", (e) => {
    const q = e.data as LimitQuestion;
    if (!questions().some((x) => x.id === q.id)) setQuestions([...questions(), q]);
  });
  await bus("inference.paper_go_on", {});
}
