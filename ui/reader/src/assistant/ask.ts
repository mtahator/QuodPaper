// Asking the library (engines/knowledge/CONTRACT.md): the question, what was found so far and the
// summaries it uses. It is kept outside the view, so that going to a paper and back loses nothing.

import { type DigestStatus, type FindResult, type Paper } from "@quodpaper/bindings";
import { createSignal } from "solid-js";

import { bus, cancelCall, onBusEvent } from "../host";
import { createCall } from "../shell/engine-call";
import { digestStore } from "./digests";
import { refreshLanguageModels } from "./explain";

export type AskStep = "understanding" | "related" | "searching" | "nearest" | "done" | "stopped" | "failed";

const [askOpen, setAskOpen] = createSignal(false);
const [question, setQuestion] = createSignal("");
const [step, setStep] = createSignal<AskStep | null>(null);
const [result, setResult] = createSignal<FindResult | null>(null);
const [error, setError] = createSignal<string | null>(null);
/** Every paper of the library, by id. */
const [library, setLibrary] = createSignal<ReadonlyMap<string, Paper>>(new Map());
const store = digestStore({ all: () => bus("knowledge.digests", {}), one: async (paper) => (await bus("knowledge.get_digest", { paper })) ?? null });
const digests = store.infos;
/** The whole summary of a paper, as it is and as it changes. */
export const watchDigest = store.watch;
const [status, setStatus] = createSignal<DigestStatus | null>(null);

export { askOpen, digests, error as askError, library, question, result as askResult, setAskOpen, setQuestion, status as digestStatus, step as askStep };

/** The section a paper is at while it is read (`12 / 30`, or nothing yet); `null` when it is not. */
export const readingStep = (paper: string): string | null => {
  const w = status()?.running ? status()?.at_work?.find((x) => x.paper === paper) : undefined;
  return w ? (w.section ? `${w.section} / ${w.sections}` : "") : null;
};

export const asking = (): boolean => ["understanding", "related", "searching"].includes(step() ?? "");
const call = createCall(cancelCall);

void onBusEvent("knowledge.finding", (e) => {
  const d = e.data as { id: string; step: AskStep; result: FindResult };
  if (d.id !== call.id() || !asking()) return;
  setResult(d.result);
  if (d.step !== "done") setStep(d.step);
});
void onBusEvent("knowledge.digesting", (e) => {
  const ended = !!status()?.running && !(e.data as DigestStatus).running;
  setStatus(e.data as DigestStatus);
  // What could not be read is said by the list alone.
  if (ended) void store.load(true).catch(() => {});
});
void onBusEvent("knowledge.digested", (e) => store.made((e.data as { paper: string }).paper));

let papers: Promise<void> | null = null;
/** Every paper, read once; from then on the events of the workspace keep it. */
function loadLibrary(): Promise<void> {
  const mine: Promise<void> = (papers ??= bus("workspace.list_papers", { limit: 10000, offset: 0, sort: "opened" }).then(
    (list) => {
      setLibrary(new Map(list.map((p) => [p.id, p])));
    },
    (e: unknown) => {
      papers = null;
      throw e;
    },
  ));
  return mine;
}
void onBusEvent("workspace.paper_", async (e) => {
  if (!papers) return;
  await papers.catch(() => {});
  const next = new Map(library());
  // Another file: its summary is of the old one.
  const was = next.get((e.data as Paper).id);
  if (was && was.file.hash !== (e.data as Paper).file.hash) void store.load(true).catch(() => {});
  if (e.kind === "workspace.paper_removed") next.delete((e.data as { paper: string }).paper);
  else if (e.kind === "workspace.paper_added" || next.has((e.data as Paper).id)) next.set((e.data as Paper).id, e.data as Paper);
  setLibrary(next);
});
void onBusEvent("bus.missed", () => {
  if (papers) {
    papers = null;
    void loadLibrary().catch(() => {});
  }
  void store.load(true).catch(() => {});
});

/** The summaries there are and the papers they are of. */
export async function refreshDigests(): Promise<void> {
  await Promise.all([store.load(), loadLibrary()]);
}

/** The view was opened: what is there, and the quick summaries of papers that have none. */
export async function enterAsk(): Promise<void> {
  await Promise.all([refreshDigests(), refreshLanguageModels()]);
  setStatus(await bus("knowledge.digest_status", null));
  if ([...library().keys()].some((id) => !digests().get(id)?.level)) await makeDigests({ full: false, auto: true });
}

/** Make summaries in the background: of these papers, or (`full`) of all. */
export async function makeDigests(i: { full: boolean; papers?: string[]; force?: boolean; auto?: boolean }): Promise<void> {
  setStatus(await bus("knowledge.digest_library", { full: i.full, papers: i.papers ?? null, force: i.force ?? false, auto: i.auto ?? false }));
}

/** The answer to how much reading many papers takes: start, or not before the app starts again. */
export async function answerCost(start: boolean): Promise<void> {
  setStatus(await bus("knowledge.digest_answer", { start }));
}

export async function stopDigests(): Promise<void> {
  await bus("knowledge.digest_stop", null);
}

export function stopAsk(): void {
  if (!asking()) return;
  setStep("stopped");
  call.stop();
}

export async function ask(text: string): Promise<void> {
  const q = text.trim();
  stopAsk();
  if (!q) return;
  setQuestion(text);
  setResult(null);
  setError(null);
  setStep("understanding");
  const r = await call.run((id) => bus("knowledge.find", { question: q, stream: { id } }, { id }));
  if (!r) return;
  if (r.ok) {
    setResult(r.value);
    setStep("done");
  } else {
    setError(r.failure.message);
    setStep("failed");
  }
}
