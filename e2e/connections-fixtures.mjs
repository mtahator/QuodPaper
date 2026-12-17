// Connections on the fixture papers, through the command line with the real engines (design
// connections-2026-12-16 §16.10). Writes what `cargo xtask connections-score` reads.
//
//   node e2e/connections-fixtures.mjs <ep.exe> <data-dir> [--force]
//
// Imports every fixture paper not yet in the library at <data-dir>, profiles the library
// (`connections.profile_library`; EP_LLM_DIR names the folder with the embedding model), and
// writes target/connections-pairs.json (edges by fixture file name), target/connections-methods.json
// (names of one method node, and stated relations) and target/connections-graph.json.

import { execFileSync } from "node:child_process";
import { readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const [ep, data] = process.argv.slice(2);
const force = process.argv.includes("--force");
const root = resolve(import.meta.dirname, "..");
const env = { ...process.env, EP_DATA_DIR: data };
const run = (args) => execFileSync(ep, args, { env, maxBuffer: 1 << 28 }).toString("utf8");
const call = (cmd, input = null) => JSON.parse(run(["call", cmd, JSON.stringify(input)]));

const folder = join(root, ".fixtures/papers");
const files = readdirSync(folder).filter((f) => f.endsWith(".pdf")).sort();
const have = new Map(call("workspace.list_papers", { offset: 0, sort: "added" }).map((p) => [p.original_name, p.id]));
for (const f of files) {
  if (!have.has(f)) have.set(f, JSON.parse(run(["import", join(folder, f)]))[0].id);
}
const name = new Map([...have].map(([f, id]) => [id, f]));

const t0 = Date.now();
const infos = call("connections.profile_library", { force });
console.log(`profiled ${infos.length} papers (${infos.filter((i) => i.vectors).length} with vectors) in ${Math.round((Date.now() - t0) / 1000)} s`);
const graph = call("connections.graph", {});
const edges = graph.edges.map((e) => ({ a: name.get(e.a), b: name.get(e.b), type: e.kind, confidence: e.confidence }));
writeFileSync(join(root, "target/connections-pairs.json"), JSON.stringify({ edges }, null, 1));
writeFileSync(join(root, "target/connections-graph.json"), JSON.stringify(graph, null, 1));

const nodes = new Map();
const get = (id) => {
  if (!nodes.has(id)) nodes.set(id, call("connections.method", { node: id }));
  return nodes.get(id);
};
for (const id of have.values()) for (const u of call("connections.methods", { paper: id })) get(u.node);
for (const n of [...nodes.values()]) for (const r of n.relations ?? []) get(r.node);
const relations = [];
const namesOf = (n) => (n.names ?? []).map((x) => x.name).slice(0, 20);
for (const n of nodes.values()) {
  const own = namesOf(n);
  own.forEach((a, i) => own.slice(i + 1).forEach((b) => relations.push({ a, b, relation: "equivalent", quotes: [] })));
  for (const r of n.relations ?? []) {
    if (r.relation === "same_family") continue;
    for (const a of own) for (const b of namesOf(get(r.node))) relations.push({ a, b, relation: r.relation, quotes: [] });
  }
}
writeFileSync(join(root, "target/connections-methods.json"), JSON.stringify({ relations }, null, 1));
console.log(`edges ${edges.length}, method nodes ${nodes.size}, relations ${relations.length}`);
