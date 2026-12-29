// Chatting with papers (P1.M6.UI.1–3, design §17.14): the chat in view, its answer while it is
// made, and Stop. State lives outside the view so closing the panel does not lose an answer.

import type { Chat, ChatInfo, ChatTurn, PaperScope } from "@quodpaper/bindings";
import { AS_TEXT, kept, oneOf, t } from "@quodpaper/kit";
import { createSignal } from "solid-js";

import { bus, cancelCall, onBusEvent } from "../host";
import { createCall, failureOf } from "../shell/engine-call";
import { why } from "../shell/NoModel";
import { chatMenu, chatWith, modelsOf, type Offered } from "../shell/where-models";
import { languageModels } from "./explain";
import { addStep, type ChatStep } from "./steps";

/** The answer being made. */
export interface Asking {
  id: string;
  question: string;
  step: ChatStep;
  /** What has been done, in words, and last what is being done: "Reading Table 1 (page 14)". */
  steps: readonly string[];
  text: string;
  /** The chat it goes into (from the first event, for a new chat). */
  chat?: string;
}

const [chat, setChat] = createSignal<Chat | null>(null);
const [scope, setScope] = createSignal<PaperScope | null>(null);
// The answer being made: what has come of it so far.
const call = createCall<Asking>(cancelCall);
const asking = call.partial;
const [failure, setFailure] = createSignal<string | null>(null);
const [chats, setChats] = createSignal<ChatInfo[]>([]);

/** Web beside the papers (design §17.18): remembered in this window until turned off. */
function readWeb(): boolean {
  try {
    return globalThis.sessionStorage?.getItem("ep.chat-web") === "1";
  } catch {
    return false;
  }
}
const [web, setWebSignal] = createSignal(readWeb());

/** What an answer may stand on (design §17.19): a way of working, kept between windows. */
export type ChatMode = "facts" | "understanding" | "quick_read";
const MODES: readonly ChatMode[] = ["facts", "understanding", "quick_read"];
const KEPT_MODE = kept<ChatMode>("ep.chat-mode", "facts", oneOf(MODES), AS_TEXT);
const [mode, setModeSignal] = createSignal<ChatMode>(KEPT_MODE.read());

export { asking, chat, chats, failure, mode, scope, web };

export function setMode(m: ChatMode): void {
  setModeSignal(m);
  KEPT_MODE.write(m);
}

export function setWeb(on: boolean): void {
  setWebSignal(on);
  try {
    globalThis.sessionStorage?.setItem("ep.chat-web", on ? "1" : "0");
  } catch {
    // A convenience.
  }
}

/** The model each chat was answered by last, kept between windows: `local/<id>` or `<server id>/<model>`. */
const KEPT_MODELS = kept<Record<string, string>>("ep.chat-models", {}, (v) => typeof v === "object" && v !== null && !Array.isArray(v));
const [ownModels, setOwnModels] = createSignal(KEPT_MODELS.read());
/** Chats whose model is remembered; the oldest go first. */
const MOST_CHATS = 300;
function keepModel(id: string, to: string | null): void {
  const { [id]: _, ...rest } = ownModels();
  const all = Object.fromEntries(Object.entries({ ...rest, ...(to ? { [id]: to } : {}) }).slice(-MOST_CHATS));
  setOwnModels(all);
  KEPT_MODELS.write(all);
}
/** The model of the chat in view: its own while that is ticked, else the one chosen last (a new chat begins with it). `from`: the one it had, when that is gone. */
export function chatModel(): { model: Offered | null; from: string | null } {
  const c = chat();
  const own = c ? (ownModels()[c.id] ?? null) : null;
  const { model, moved } = chatWith(languageModels(), own);
  return { model, from: moved ? own : null };
}
/** The person picked a model in the menu: the chat in view keeps it. */
export function pickModel(to: string): void {
  const c = chat();
  if (c) keepModel(c.id, to);
}
/** There are models, and none is ticked for the chat: nothing is sent. */
export const noneTicked = (): boolean => modelsOf(languageModels()).length > 0 && chatMenu(languageModels()).length === 0;

let listening = false;
/** Called with the chat's id when the turn of a question is kept. */
const keptIn = new Map<string, (chat: string) => void>();
/** Longest wait for a stopped question to be kept. */
const KEEP_MS = 3000;
/** Counts the times another chat was opened, or a new one started. */
let view = 0;

/** The words for a step nobody described. */
function plain(step: ChatStep): string {
  if (step === "finding") return t("chat.step.finding_any");
  return t(`chat.step.${step === "done" ? "checking" : step}`);
}

function listen(): void {
  if (listening) return;
  listening = true;
  void onBusEvent("knowledge.chatting", (e) => {
    const d = e.data as { id: string; chat: string; step: ChatStep; text?: string | null; detail?: string | null };
    if (d.step === "done") keptIn.get(d.id)?.(d.chat);
    call.stream(d.id, (before) => {
      const a = before as Asking;
      return { ...a, chat: d.chat, step: d.step, steps: addStep(a.steps, a.step, d, plain), text: d.text ?? a.text };
    });
  });
  // The tools look before the chat is asked.
  void onBusEvent("orchestration.looking", (e) => {
    const d = e.data as { id: string; detail: string };
    call.stream(d.id, (before) => {
      const a = before as Asking;
      return { ...a, steps: addStep(a.steps, a.step, { step: a.step, detail: d.detail }, plain) };
    });
  });
}

/** The papers a new chat is about; a chat in view keeps its own. */
export function chooseScope(s: PaperScope | null): void {
  setScope(s);
  if (chat() && JSON.stringify(chat()?.scope) !== JSON.stringify(s)) setChat(null);
}

/** Start again with no chat in view. */
export function newChat(): void {
  view++;
  stopAnswer();
  setChat(null);
  setFailure(null);
}

/** The chats about a paper. */
export async function loadChats(paper: string): Promise<void> {
  setChats(await bus("knowledge.chats", { scope: { papers: [paper] } }).catch(() => []));
}

/** Show a kept chat; whether it is still there. */
export async function openChat(id: string): Promise<boolean> {
  view++;
  stopAnswer();
  const c = await bus("knowledge.chat", { id }).catch(() => null);
  setChat(c);
  if (c) setScope(c.scope);
  setFailure(null);
  return c !== null;
}

/** Ask a question in the chat in view (a new chat when none); `outside`: the papers could not answer
 * it and the person asks outside sources (P1.M6.KNO.6). The web is asked too while Web is on. */
export async function ask(question: string, outside = false): Promise<ChatTurn | null> {
  const q = question.trim();
  if (!q || asking() || noneTicked()) return null;
  listen();
  setFailure(null);
  const c = chat();
  const here = view;
  const model = chatModel().model?.to ?? null;
  const outcome = await call.run(async (id) => {
    call.stream(id, () => ({ id, question: q, step: "planning", steps: [plain("planning")], text: "" }));
    if (c && model) keepModel(c.id, model);
    const kept = new Promise<string | null>((done) => keptIn.set(id, (at) => {
      if (model) keepModel(at, model);
      done(at);
    }));
    try {
      const turn = await bus(
        "orchestration.chat",
        { chat: c?.id ?? null, scope: c ? null : scope(), question: q, outside, web: web(), mode: mode(), model, stream: { id } },
        { id },
      );
      // The turn is kept by the engine; read the chat back (a new one is named by the events).
      const at = c?.id ?? asking()?.chat;
      if (at) setChat(await bus("knowledge.chat", { id: at }).catch(() => c));
      return turn;
    } catch (e) {
      // A stopped question is kept a moment after the call ends; a new chat has its name only then.
      const stopped = failureOf(e).kind === "cancelled";
      const named = stopped ? await Promise.race([kept, new Promise<null>((r) => setTimeout(() => r(null), KEEP_MS))]) : null;
      const cur = chat();
      const at = cur?.id ?? named;
      if (at && here === view) setChat(await bus("knowledge.chat", { id: at }).catch(() => cur));
      throw e;
    } finally {
      keptIn.delete(id);
    }
  });
  if (outcome && !outcome.ok && outcome.failure.kind !== "cancelled") setFailure(why(outcome.failure));
  return outcome?.ok ? outcome.value : null;
}

/** Stop the answer being made; what is there is kept as stopped. */
export function stopAnswer(): void {
  call.cancel();
}

/** Rename a chat. */
export async function renameChat(id: string, title: string): Promise<void> {
  await bus("knowledge.rename_chat", { id, title });
  if (chat()?.id === id) setChat((c) => (c ? { ...c, title } : c));
  setChats((l) => l.map((x) => (x.id === id ? { ...x, title } : x)));
}

/** Remove a chat. */
export async function removeChat(id: string): Promise<void> {
  await bus("knowledge.remove_chat", { id });
  keepModel(id, null);
  if (chat()?.id === id) setChat(null);
  setChats((l) => l.filter((x) => x.id !== id));
}
