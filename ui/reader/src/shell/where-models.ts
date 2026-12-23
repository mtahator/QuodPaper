// Where models run (plan 2026-12-12 C3): the kinds of work, where each goes by default, and the
// choices the routing table offers. Pure, so it is tested without the app.

import type { LlmRuns, LlmServer } from "@quodpaper/bindings";

/** The kinds of work the routing table shows, in its order. */
export const KINDS = ["chat", "reading", "explain", "digest", "links", "notes", "sorting", "translate"] as const;
export type Kind = (typeof KINDS)[number];

/** Kinds that go to a server in Hybrid unless the person chose otherwise (as the engine does). */
const SERVED_IN_HYBRID: readonly string[] = ["chat", "reading"];

/** `<server id>/<model>` of every model offered by a server, with a label. */
export function serverModels(servers: readonly LlmServer[]): [string, string][] {
  return servers.flatMap((s) => (s.models ?? []).map((m) => [`${s.id}/${m}`, `${m} · ${s.name}`] as [string, string]));
}

/** What the dot beside a model says: being checked, answered, did not answer, or not checked yet. */
export type Light = "loading" | "ok" | "failed" | "unknown";

export function lightOf(server: LlmServer, model: string, checking: ReadonlySet<string>): Light {
  if (checking.has(`${server.id}/${model}`)) return "loading";
  const c = server.checks?.[model];
  return c ? (c.ok ? "ok" : "failed") : "unknown";
}

/** Where a kind of work goes now: its own route, or the default of the switch. */
export function routeOf(kind: string, runs: LlmRuns, routes: Record<string, string>, servers: readonly LlmServer[]): string {
  const own = routes[kind];
  // As the engine does: a model that failed its check is not chosen by itself.
  const first = servers.flatMap((s) => (s.models ?? []).filter((m) => s.checks?.[m]?.ok !== false).map((m) => `${s.id}/${m}`))[0];
  if (runs === "local") return "local";
  if (runs === "api") return own && own !== "local" ? own : (first ?? "local");
  return own ?? (SERVED_IN_HYBRID.includes(kind) && first ? first : "local");
}

/** The routes with one kind set; a choice equal to the default is not kept. */
export function withRoute(kind: string, to: string, runs: LlmRuns, routes: Record<string, string>, servers: readonly LlmServer[]): Record<string, string> {
  const next = { ...routes };
  delete next[kind];
  if (routeOf(kind, runs, next, servers) !== to) next[kind] = to;
  return next;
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
