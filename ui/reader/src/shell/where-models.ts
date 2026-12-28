// Where models run (plan 2026-12-12 C3): the kinds of work, where each goes by default, and the
// choices the routing table offers. Pure, so it is tested without the app.

import type { LlmEquationsCheck, LlmModels, LlmRuns, LlmServer } from "@quodpaper/bindings";
import type { RunState } from "@quodpaper/kit";

/** The kinds of work the routing table shows, in its order. */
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

/** Kinds that go to a server in Hybrid unless the person chose otherwise (as the engine does). */
const SERVED_IN_HYBRID: readonly string[] = ["chat", "reading"];

/** `<server id>/<model>` of every model offered by a server, with a label. */
export function serverModels(servers: readonly LlmServer[]): [string, string][] {
  return servers.flatMap((s) => (s.models ?? []).map((m) => [`${s.id}/${m}`, `${m} · ${s.name}`] as [string, string]));
}

/** The dot of a server's model: being checked, answered, did not answer, or not checked yet. */
export function lightOf(server: LlmServer, model: string, checking: ReadonlySet<string>): RunState {
  if (checking.has(`${server.id}/${model}`)) return "loading";
  const c = server.checks?.[model];
  return c ? (c.ok ? "ok" : "failed") : "off";
}

/** Where a kind of work goes now: its own route, or the default of the switch. */
export function routeOf(kind: string, runs: LlmRuns, routes: Record<string, string>, servers: readonly LlmServer[]): string {
  const own = routes[kind];
  // As the engine does: a model that failed its check is not chosen by itself.
  const first = servers.flatMap((s) => (s.models ?? []).filter((m) => s.checks?.[m]?.ok !== false).map((m) => `${s.id}/${m}`))[0];
  if (runs === "local") return "local";
  if (kind === EQUATIONS) return own ?? "local";
  if (runs === "api") return own && own !== "local" ? own : (first ?? "local");
  return own ?? (SERVED_IN_HYBRID.includes(kind) && first ? first : "local");
}

/** The server and model that answer this kind of work now; null when it stays on this computer. */
export function servedNow(kind: string, all: LlmModels | null): { server: LlmServer; model: string } | null {
  const servers = all?.servers ?? [];
  const to = routeOf(kind, all?.runs ?? "local", (all?.routes ?? {}) as Record<string, string>, servers);
  const server = servers.find((s) => to.startsWith(`${s.id}/`));
  return server ? { server, model: to.slice(server.id.length + 1) } : null;
}

/**
 * Whether this kind of work has a model that answers it: the server's it goes to, else one on this
 * computer (a chat model and a program to run it).
 */
export function canAnswer(kind: Kind, all: LlmModels | null): boolean {
  if (!all) return false;
  return !!servedNow(kind, all) || (all.runtime.backend !== "none" && all.models.some((m) => m.kind === "chat"));
}

/** Whether pictures can be looked at: always on this computer, wherever the other work goes. */
export const canSee = (all: LlmModels | null): boolean => !!all && all.runtime.backend !== "none" && !!all.vision;

/** The routes with one kind set; a choice equal to the default is not kept. */
export function withRoute(kind: string, to: string, runs: LlmRuns, routes: Record<string, string>, servers: readonly LlmServer[]): Record<string, string> {
  const next = { ...routes };
  delete next[kind];
  if (routeOf(kind, runs, next, servers) !== to) next[kind] = to;
  return next;
}

/**
 * The choice that makes `to` (a server's model, or `local`) do this kind of work, and leaves every
 * other kind where it goes now: picking a model in the chat moves the chat alone.
 */
export function kindWith(kind: Kind, to: string, runs: LlmRuns, routes: Record<string, string>, servers: readonly LlmServer[]): { runs: LlmRuns; routes: Record<string, string> } {
  const next: LlmRuns = to === "local" ? (runs === "api" ? "hybrid" : runs) : runs === "local" ? "hybrid" : runs;
  let out = { ...routes };
  if (next !== runs) for (const k of KINDS) out = withRoute(k, routeOf(k, runs, routes, servers), next, out, servers);
  return { runs: next, routes: withRoute(kind, to, next, out, servers) };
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

/** The routes after adding a server with these rows: each ticked kind goes to its row's model. */
export function routesFromRows(server: string, rows: readonly ModelRow[], routes: Record<string, string>): Record<string, string> {
  const next = { ...routes };
  for (const r of rows) {
    const m = r.model.trim();
    if (m) for (const k of r.kinds) next[k] = `${server}/${m}`;
  }
  return next;
}

/** Tick a kind in one row: a kind of work has one model, so it leaves the other rows. */
export function tickKind(rows: readonly ModelRow[], at: number, kind: string, on: boolean): ModelRow[] {
  return rows.map((r, i) => ({ ...r, kinds: i === at ? (on ? [...r.kinds.filter((k) => k !== kind), kind] : r.kinds.filter((k) => k !== kind)) : on ? r.kinds.filter((k) => k !== kind) : r.kinds }));
}

type Routes = Record<string, string>;
type Choice = { runs: LlmRuns; routes: Routes };

/** How the page says where work is done: on this computer, all by one service, or each kind by itself. */
export type Mode = "local" | "everything" | "custom";

/** Read from what is chosen, so nothing more is kept: *Everything* is one model for every kind, equations too. */
export function modeOf(all: LlmModels | null): Mode {
  if (!all || (all.runs ?? "local") === "local" || serverModels(all.servers ?? []).length === 0) return "local";
  const to = new Set(ROUTED.map((k) => routeOf(k, all.runs ?? "local", (all.routes ?? {}) as Routes, all.servers ?? [])));
  return all.runs === "api" && to.size === 1 && !to.has("local") ? "everything" : "custom";
}

/** One model does every kind of work. */
export const everything = (to: string): Choice => ({ runs: "api", routes: Object.fromEntries(ROUTED.map((k) => [k, to])) });

/**
 * Each kind by itself: `changed` as given, the others where they go now. Equations stay without a
 * word when nothing was ever chosen for them: *local* there means that the person said no.
 */
export function custom(all: LlmModels | null, changed: Routes = {}): Choice {
  const now = (k: string): string => routeOf(k, all?.runs ?? "local", (all?.routes ?? {}) as Routes, all?.servers ?? []);
  const said = ROUTED.filter((k) => k !== EQUATIONS || (all?.routes as Routes | undefined)?.[k]);
  return { runs: "hybrid", routes: { ...Object.fromEntries(said.map((k) => [k, now(k)])), ...changed } };
}

/** What a newly connected model is chosen for: every kind (null), or these and the rest as it was. */
export const connectedFor = (all: LlmModels | null, to: string, kinds: readonly string[] | null): Choice =>
  // The list the kinds were ticked in has equations too: left out, they are not wanted.
  kinds === null ? everything(to) : custom(all, { [EQUATIONS]: (all?.routes as Routes | undefined)?.[EQUATIONS] ?? "local", ...Object.fromEntries(kinds.map((k) => [k, to])) });

/** The model that does most of the work now, or the first that may be used: where a kind goes when it is switched on. */
export function mainModel(all: LlmModels | null): string {
  const servers = all?.servers ?? [];
  const n = new Map<string, number>();
  for (const k of ROUTED) {
    const to = routeOf(k, all?.runs ?? "local", (all?.routes ?? {}) as Routes, servers);
    if (to !== "local") n.set(to, (n.get(to) ?? 0) + 1);
  }
  const most = [...n].sort((a, b) => b[1] - a[1])[0]?.[0];
  return most ?? routeOf("chat", "api", {}, servers);
}

/** Whether a model on this computer does this kind of work; no local one looks at equations for others. */
export const doneHere = (kind: string, all: LlmModels | null): boolean =>
  kind !== EQUATIONS && !!all && all.runtime.backend !== "none" && all.models.some((m) => m.kind === "chat");

/**
 * The model equations go to, or would go to: `offered` when a service is connected and nothing was
 * ever chosen for them (it was connected with an older version). Nothing is sent to that one
 * before the person says yes.
 */
export function equationModel(all: LlmModels | null): { server: LlmServer; model: string; offered: boolean } | null {
  const by = servedNow(EQUATIONS, all);
  if (by) return { ...by, offered: false };
  if ((all?.runs ?? "local") === "local" || (all?.routes as Routes | undefined)?.[EQUATIONS]) return null;
  const to = mainModel(all);
  const server = all?.servers?.find((s) => to.startsWith(`${s.id}/`));
  return server ? { server, model: to.slice(server.id.length + 1), offered: true } : null;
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
  if (!by) return { is: serverModels(all?.servers ?? []).length > 0 ? "off" : "none" };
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
