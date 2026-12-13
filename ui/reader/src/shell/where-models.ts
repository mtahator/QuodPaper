// Where models run (plan 2026-12-12 C3): the kinds of work, where each goes by default, and the
// choices the routing table offers. Pure, so it is tested without the app.

import type { LlmRuns, LlmServer } from "@electropaper/bindings";

/** The kinds of work the routing table shows, in its order. */
export const KINDS = ["chat", "explain", "digest", "links", "notes", "sorting"] as const;
export type Kind = (typeof KINDS)[number];

/** Kinds that go to a server in Hybrid unless the person chose otherwise (as the engine does). */
const SERVED_IN_HYBRID: readonly string[] = ["chat", "matrix", "methods"];

/** `<server id>/<model>` of every model offered by a server, with a label. */
export function serverModels(servers: readonly LlmServer[]): [string, string][] {
  return servers.flatMap((s) => (s.models ?? []).map((m) => [`${s.id}/${m}`, `${m} · ${s.name}`] as [string, string]));
}

/** Where a kind of work goes now: its own route, or the default of the switch. */
export function routeOf(kind: string, runs: LlmRuns, routes: Record<string, string>, servers: readonly LlmServer[]): string {
  const own = routes[kind];
  const first = serverModels(servers)[0]?.[0];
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
