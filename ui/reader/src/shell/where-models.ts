// Where models run (plan 2026-12-12 C3): the kinds of work, where each goes by default, and the
// choices the routing table offers. Pure, so it is tested without the app.

import type { LlmModels, LlmRuns, LlmServer } from "@quodpaper/bindings";
import type { RunState } from "@quodpaper/kit";

/** The kinds of work the routing table shows, in its order. */
export const KINDS = ["chat", "reading", "explain", "digest", "links", "notes", "sorting", "translate"] as const;
export type Kind = (typeof KINDS)[number];

/**
 * Checking equations shows a server the picture of a formula, so it has no default: nothing goes
 * until the person picks a model for it, and "all work" leaves it out (as the engine does).
 */
export const EQUATIONS = "equations";
/** Every kind a person can route by hand. */
export const ROUTED = [...KINDS, EQUATIONS] as const;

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

/** The choices for a kind of work: with "API only" nothing else stays here, and equations may go nowhere. */
export function choicesOf(kind: string, runs: LlmRuns, offered: readonly [string, string][], names: { here: string; nowhere: string }): [string, string][] {
  if (kind === EQUATIONS) return [["local", names.nowhere], ...offered];
  return runs === "api" ? [...offered] : [["local", names.here], ...offered];
}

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
