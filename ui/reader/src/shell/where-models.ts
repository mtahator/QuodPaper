// Which model does which work (docs/design/plan-0.3.1.md, *The main AI page*): the models of each
// mode, the ones offered in the chat, and the one of every other kind of work. The engine says
// where work goes (`now`); nothing here decides it again. Pure, so it is tested without the app.

import type { LlmEquationsCheck, LlmModel, LlmModelCheck, LlmModels, LlmRuns, LlmServer } from "@quodpaper/bindings";
import type { IconName, RunState } from "@quodpaper/kit";

import { type Reason, whyNot } from "./connect.ts";

/** The kinds of work, in the order they are shown. */
export const KINDS = ["chat", "reading", "explain", "digest", "links", "notes", "sorting", "translate"] as const;
export type Kind = (typeof KINDS)[number];

/**
 * Checking equations shows a server the picture of a formula, so the engine has no default for it:
 * it goes where a route says. Connecting a service for everything writes that route (ADR-020).
 */
export const EQUATIONS = "equations";
/** Every kind of work a service can do. */
export const ROUTED = [...KINDS, EQUATIONS] as const;
export type Work = (typeof ROUTED)[number];

/** How much each kind of work sends for one paper (measured, docs/design/plan-0.3.1.md, phase 1b). */
export const USES: Record<Work, "little" | "medium" | "much"> = {
  chat: "medium",
  reading: "much",
  explain: "little",
  digest: "much",
  links: "little",
  notes: "little",
  sorting: "little",
  translate: "little",
  equations: "much",
};

/** The sign of each kind of work. */
export const WORK_ICON: Record<Work, IconName> = {
  chat: "message-circle",
  reading: "book-open",
  explain: "sparkles",
  digest: "brain",
  links: "link",
  notes: "notebook-pen",
  sorting: "folder",
  translate: "languages",
  equations: "sigma",
};

/** Where a model stands: what its last answer or failure said, in real work or in a test. */
export type State = "working" | "testing" | "untested" | "key" | "credit" | "busy" | "silent";
export interface Standing {
  state: State;
  run: RunState;
  /** What went wrong, and the words of the service. */
  why?: Reason;
  error?: string;
  /** When the service said that it can be asked again. */
  again?: number;
}
const RUN: Record<State, RunState> = { working: "ok", testing: "loading", untested: "off", key: "failed", credit: "limit", busy: "limit", silent: "failed" };
const stands = (state: State, more: Partial<Standing> = {}): Standing => ({ state, run: RUN[state], ...more });
/** A fault of the account is one of the service: it counts for all its models. */
const shared = (c: LlmModelCheck | undefined): boolean => !!c?.error && ["key", "credit"].includes(whyNot(c.error));

export function standing(server: LlmServer, model: string, checking: ReadonlySet<string> = new Set(), now: number = Date.now()): Standing {
  if (checking.has(`${server.id}/${model}`)) return stands("testing");
  const own = server.checks?.[model];
  // The newest word on the account: an answer after a fault of the key or the credit ends it for all.
  const said = Object.values(server.checks ?? {}).filter((c) => c && (c.ok || shared(c)));
  const last = said.reduce<LlmModelCheck | undefined>((a, c) => (!a || (c.at ?? 0) > (a.at ?? 0) || ((c.at ?? 0) === (a.at ?? 0) && c === own) ? c : a), undefined);
  const c = shared(last) ? last : own;
  if (!c || (!c.ok && !c.error) || (c !== last && shared(c))) return stands("untested");
  if (c.ok) return stands("working");
  const why = whyNot(c.error ?? "");
  const again = c.again_at && c.again_at > now ? { again: c.again_at } : {};
  return stands(why === "key" || why === "credit" || why === "busy" ? why : "silent", { why, error: c.error ?? "", ...again });
}
/** Something is wrong with it, and the person can do something about it. */
export const faulty = (s: Standing): boolean => ["key", "credit", "busy", "silent"].includes(s.state);

type Routes = Record<string, string>;
const routesOf = (all: LlmModels | null): Routes => (all?.routes ?? {}) as Routes;

/** Where a kind of work goes now, as the engine says: `local`, `local/<model id>`, `<server id>/<model>` or `off`; null when it has no model. */
export const whereTo = (kind: string, all: LlmModels | null): string | null => (all?.now as Routes | undefined)?.[kind] ?? null;

/** The server and model that answer this kind of work now; null when it stays on this computer. */
export function servedNow(kind: string, all: LlmModels | null): { server: LlmServer; model: string } | null {
  const to = whereTo(kind, all);
  const server = to === null ? undefined : all?.servers?.find((s) => to.startsWith(`${s.id}/`));
  return server && to ? { server, model: to.slice(server.id.length + 1) } : null;
}

/** The models of this computer that write answers, in the order they are tried; not those taken off the list. */
export function localModels(all: LlmModels | null): LlmModel[] {
  const chat = (all?.models ?? []).filter((m) => m.kind === "chat" && !all?.hidden?.includes(m.id));
  const first = (all?.order ?? []).flatMap((id) => chat.filter((m) => m.id === id));
  return [...first, ...chat.filter((m) => !first.includes(m))];
}

/** `local` is the first model of the order: written as that one, to compare and to show it. */
export function plain(to: string | null, all: LlmModels | null): string | null {
  if (to !== "local") return to;
  const first = localModels(all)[0];
  return first ? `local/${first.id}` : null;
}

/** Whether this kind of work has a model that answers it: a server's, or one on this computer with a program to run it. */
export function canAnswer(kind: Kind, all: LlmModels | null): boolean {
  const to = plain(whereTo(kind, all), all);
  if (!all || !to || to === "off") return false;
  return !!servedNow(kind, all) || (all.runtime.backend !== "none" && localModels(all).some((m) => to === `local/${m.id}`));
}

/** Whether pictures can be looked at: always on this computer, wherever the other work goes. */
export const canSee = (all: LlmModels | null): boolean => !!all && all.runtime.backend !== "none" && !!all.vision;

/** The modes, in the order of their cards. */
export const MODES = [
  { id: "api", icon: "cloud" },
  { id: "local", icon: "laptop" },
  { id: "hybrid", icon: "shuffle" },
] as const satisfies readonly { id: LlmRuns; icon: string }[];

/** Whether a server runs on this computer or at home, and not at a service elsewhere. */
export const isNear = (s: LlmServer): boolean => !!s.on_this_computer || !!s.at_home;
/** The servers of a mode, as the engine has them: *Local* never sends to a service elsewhere. */
export const belongs = (runs: LlmRuns, s: LlmServer): boolean => runs === "hybrid" || isNear(s) === (runs === "local");

/** A model a mode offers. */
export interface Offered {
  /** As a choice is written: `local/<model id>` or `<server id>/<model>`. */
  to: string;
  name: string;
  /** The server that runs it; none for a file on this computer. */
  server?: LlmServer;
  /** The model as its server calls it. */
  model?: string;
  local?: LlmModel;
}

/** The models of a mode, in the order of the cards: services elsewhere, files on this computer, servers here and at home. */
export function modelsOf(all: LlmModels | null, runs: LlmRuns = all?.runs ?? "local"): Offered[] {
  const files = runs === "api" ? [] : localModels(all).map((m): Offered => ({ to: `local/${m.id}`, name: m.name, local: m }));
  const servers = (all?.servers ?? []).filter((s) => belongs(runs, s));
  const served = (list: LlmServer[]): Offered[] => list.flatMap((s) => (s.models ?? []).map((m): Offered => ({ to: `${s.id}/${m}`, name: m, server: s, model: m })));
  return [...served(servers.filter((s) => !isNear(s))), ...files, ...served(servers.filter(isNear))];
}
/** Where it runs: at a service elsewhere, on this computer, or on another one at home. */
export const placeOf = (m: Offered): "online" | "here" | "home" => (!m.server || m.server.on_this_computer ? "here" : m.server.at_home ? "home" : "online");
/** It is asked over the internet. */
export const isOnline = (m: Offered): boolean => placeOf(m) === "online";
/** It read pictures of equations when it was tried; of others nothing is said. */
export const seesPictures = (m: Offered): boolean => (m.server?.checks?.[m.model ?? ""]?.equations?.right ?? 0) > 0;

/** Where a model stands; a file on this computer works, or did not start. */
export const standingOf = (m: Offered, checking?: ReadonlySet<string>): Standing =>
  m.server ? standing(m.server, m.model ?? m.name, checking) : m.local?.problem ? stands("silent", { why: "other", error: m.local.problem }) : stands("working");

/** The models ticked for the chat: the whole of its menu, in the order of the cards. */
export function chatMenu(all: LlmModels | null): Offered[] {
  const ticked = new Set((all?.chat ?? []).map((to) => plain(to, all)));
  return modelsOf(all).filter((m) => ticked.has(m.to));
}
/** The chat with one model more, or without one. */
export function withChat(all: LlmModels | null, to: string, on: boolean): string[] {
  const rest = chatMenu(all).map((m) => m.to).filter((x) => x !== to);
  return on ? [...rest, to] : rest;
}
/**
 * The model of a chat: its own while that is in the menu, else the one chosen last, else the first.
 * `moved`: it had one that is no longer there.
 */
export function chatWith(all: LlmModels | null, own: string | null): { model: Offered | null; moved: boolean } {
  const menu = chatMenu(all);
  const at = (to: string | null): Offered | undefined => menu.find((m) => m.to === plain(to, all));
  const kept = own === null ? undefined : at(own);
  return { model: kept ?? at(whereTo("chat", all)) ?? menu[0] ?? null, moved: own !== null && !kept && all !== null };
}

/** The kinds of work a model does now in this mode, the chat when it is ticked there. */
export const worksOf = (all: LlmModels | null, to: string): Work[] => ROUTED.filter((k) => (k === "chat" ? chatMenu(all).some((m) => m.to === to) : plain(whereTo(k, all), all) === to));

/** One kind of work given to a model, or switched off; the others stay as chosen. */
export const withWork = (all: LlmModels | null, kind: string, to: string): Routes => ({ ...routesOf(all), [kind]: to });

/** One model for all: the one chosen last in the chat, for every kind of work that is not off, and for equations only where they have a model. Null when it is so already, or cannot be. */
export function oneForAll(all: LlmModels | null): { model: Offered; choice: { chat: string[]; chat_model: string; routes: Routes } } | null {
  const model = chatWith(all, null).model;
  if (!model) return null;
  const { to } = model;
  const takes = ROUTED.filter((k) => k !== "chat" && whereTo(k, all) !== "off" && (k !== EQUATIONS || (!!model.server && whereTo(k, all) !== null)));
  const used = new Set([...chatMenu(all).map((m) => m.to), ...takes.map((k) => plain(whereTo(k, all), all))]);
  return used.size < 2 ? null : { model, choice: { chat: [to], chat_model: to, routes: { ...routesOf(all), ...Object.fromEntries(takes.map((k) => [k, to])) } } };
}

/** A model named in *Add a server*, with the kinds of work it is to do. */
export interface ModelRow {
  model: string;
  kinds: string[];
}

/** The model names of the rows, trimmed, once each, in order. */
export function rowModels(rows: readonly ModelRow[]): string[] {
  return [...new Set(rows.map((r) => r.model.trim()).filter(Boolean))];
}

/** Tick a kind in one row: a kind of work has one model, so it leaves the other rows. */
export function tickKind(rows: readonly ModelRow[], at: number, kind: string, on: boolean): ModelRow[] {
  return rows.map((r, i) => ({ ...r, kinds: i === at ? (on ? [...r.kinds.filter((k) => k !== kind), kind] : r.kinds.filter((k) => k !== kind)) : on ? r.kinds.filter((k) => k !== kind) : r.kinds }));
}

/** The mode a newly connected model is used in: its own, or *Hybrid* where that is on or where other work stays elsewhere. */
export const modeFor = (runs: LlmRuns, server: LlmServer, kinds: readonly string[] | null): LlmRuns =>
  belongs(runs, server) ? runs : kinds === null ? (isNear(server) ? "local" : "api") : "hybrid";

/**
 * What a newly connected model does: every kind of work (null), or these, and the rest as it was.
 * `all` is that mode already, `before` the one the person came from: a mode without choices of its
 * own goes on as that one. In the chat the older ones stay ticked beside it; connected for
 * everything, it is also the one that new chats begin with. A mode without routes was never set
 * up: at most it has the one model that answers by itself.
 */
export function connectedFor(all: LlmModels | null, before: LlmModels | null, to: string, kinds: readonly string[] | null): { chat: string[]; chat_model?: string; routes: Routes } {
  const fresh = Object.keys(routesOf(all)).length === 0 && (all?.chat ?? []).every((m) => m === whereTo("chat", all));
  const from = fresh && kinds !== null ? before : all;
  const goes = kinds ?? ROUTED;
  const now: Routes = {};
  for (const k of ROUTED) {
    const at = whereTo(k, from);
    // It went there by itself, for want of another model: nobody ticked it.
    if (at) now[k] = at === to && routesOf(from)[k] !== to ? "off" : at;
  }
  // The list the kinds were ticked in has equations too: left out, they are not wanted.
  const routes: Routes = { ...now, [EQUATIONS]: now[EQUATIONS] ?? "off", ...Object.fromEntries(goes.map((k) => [k, to])) };
  delete routes["chat"];
  return { routes, chat: withChat(from, to, goes.includes("chat")), ...(kinds === null ? { chat_model: to } : {}) };
}

/** The server's model that does most of the work now, else the first of the mode. */
function mainModel(all: LlmModels | null): string | null {
  const n = new Map<string, number>();
  for (const k of ROUTED) {
    const by = servedNow(k, all);
    if (by) n.set(`${by.server.id}/${by.model}`, (n.get(`${by.server.id}/${by.model}`) ?? 0) + 1);
  }
  return [...n].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
}

/**
 * The model equations go to, or would go to: `offered` when a service is connected and nothing was
 * ever chosen for them (it was connected with an older version). Nothing is sent to that one
 * before the person says yes.
 */
export function equationModel(all: LlmModels | null): { server: LlmServer; model: string; offered: boolean } | null {
  const by = servedNow(EQUATIONS, all);
  if (by) return { ...by, offered: false };
  if (whereTo(EQUATIONS, all) || routesOf(all)[EQUATIONS]) return null;
  const to = mainModel(all);
  const server = all?.servers?.find((s) => to?.startsWith(`${s.id}/`));
  return server && to ? { server, model: to.slice(server.id.length + 1), offered: true } : null;
}

/** What is known about the model for equations. `off`: there is a service, and the person keeps equations from it. */
export type EquationState =
  | { is: "none" | "off" }
  | { is: "offered"; model: string }
  | { is: "trying" | "unknown"; model: string }
  | { is: "fault"; model: string; why: string }
  | { is: "suitable" | "mistakes" | "slow"; model: string; check: LlmEquationsCheck };

/** `trying` and `fault` are of the model they name (`<server id>/<model>`); an old one says nothing about a new choice. */
export function equationState(all: LlmModels | null, trying: string | null, fault: { at: string; why: string } | null): EquationState {
  const by = equationModel(all);
  if (!by) return { is: modelsOf(all).some((m) => m.server) ? "off" : "none" };
  if (by.offered) return { is: "offered", model: by.model };
  const { model, server } = by;
  const at = `${server.id}/${model}`;
  if (trying === at) return { is: "trying", model };
  if (fault?.at === at) return { is: "fault", model, why: fault.why };
  const check = server.checks?.[model]?.equations;
  return check ? { is: check.fit, model, check } : { is: "unknown", model };
}

/** The limits a person picks from; anything else is a number of their own. */
export const LIMITS = { low: 30_000, normal: 100_000, none: 0 } as const;
export type Limit = keyof typeof LIMITS | "own";
export const limitOf = (n: number): Limit => (Object.keys(LIMITS) as (keyof typeof LIMITS)[]).find((k) => LIMITS[k] === n) ?? "own";

/** 42000 as *42k*, 1250000 as *1.3M*; a few tokens as they are. */
export function tokens(n: number): string {
  if (n < 1000) return String(n);
  return n < 999_500 ? `${Math.round(n / 1000)}k` : `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M`;
}
