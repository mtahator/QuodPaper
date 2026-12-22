// Connections on the fixture papers, through the command line with the real engines (design
// connections-2026-12-16 §16.10). A tool, not a suite: it writes what `cargo xtask eval
// connections` reads.
//
//   node e2e/connections-fixtures.mjs <ep.exe> <data-dir> [--force] [--out <dir>]
//
// Imports every fixture paper not yet in the library at <data-dir>, profiles the library
// (`connections.profile_library`; EP_LLM_DIR names the folder with the embedding model), and
// writes connections-pairs.json (edges by fixture file name), connections-methods.json (names of
// one method node, and stated relations) and connections-graph.json to <dir> (default: target).
//
// The quotes of a relation are the words the app shows for the two methods in the papers that use
// them (`connections.methods`); each is marked `found` when it stands in the text of its page.

import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const argv = process.argv.slice(2);
const [ep, data] = argv;
const force = argv.includes("--force");
const root = resolve(import.meta.dirname, "..");
const out = argv.includes("--out") ? resolve(argv[argv.indexOf("--out") + 1]) : join(root, "target");
const env = { ...process.env, EP_DATA_DIR: data };
const run = (args) => execFileSync(ep, args, { env, maxBuffer: 1 << 28 }).toString("utf8");
const call = (cmd, input = null) => JSON.parse(run(["call", cmd, JSON.stringify(input)]));

const folder = join(root, ".fixtures/papers");
const files = readdirSync(folder).filter((f) => f.endsWith(".pdf")).sort();
const papers = () => call("workspace.list_papers", { offset: 0, sort: "added" });
const have = new Map(papers().map((p) => [p.original_name, p.id]));
for (const f of files) {
  if (!have.has(f)) have.set(f, JSON.parse(run(["import", join(folder, f)]))[0].id);
}
const name = new Map([...have].map(([f, id]) => [id, f]));
const fileOf = new Map(papers().map((p) => [p.id, p.file]));

const t0 = Date.now();
const infos = call("connections.profile_library", { force });
console.log(`profiled ${infos.length} papers (${infos.filter((i) => i.vectors).length} with vectors) in ${Math.round((Date.now() - t0) / 1000)} s`);
const graph = call("connections.graph", {});
const edges = graph.edges.map((e) => ({ a: name.get(e.a), b: name.get(e.b), type: e.kind, confidence: e.confidence }));
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "connections-pairs.json"), JSON.stringify({ papers: files, edges }, null, 1));
writeFileSync(join(out, "connections-graph.json"), JSON.stringify(graph, null, 1));

// A quote stands when its letters are in the text of its page (or runs on to the next one):
// line breaks, hyphens at line ends, soft hyphens and ligatures do not matter.
const letters = (s) => s.normalize("NFKC").replace(/\u00ad/g, "").replace(/-\s+/g, "").replace(/\s+/g, "").toLowerCase();
const pages = new Map();
function pageText(paper, page) {
  const key = `${paper} ${page}`;
  if (!pages.has(key)) {
    let text = "";
    try {
      text = call("document.text", { file: fileOf.get(paper), page }).text;
    } catch {} // past the last page
    pages.set(key, text);
  }
  return pages.get(key);
}
const stands = (paper, page, quote) => letters(quote) !== "" && letters(`${pageText(paper, page)}\n${pageText(paper, page + 1)}`).includes(letters(quote));

/** node → the quotes of the papers that use it. */
const quotesOf = new Map();
const nodes = new Map();
const get = (id) => {
  if (!nodes.has(id)) nodes.set(id, call("connections.method", { node: id }));
  return nodes.get(id);
};
for (const id of have.values()) {
  for (const u of call("connections.methods", { paper: id })) {
    get(u.node);
    const list = quotesOf.get(u.node) ?? [];
    list.push({ text: u.quote, found: stands(id, u.page, u.quote), paper: name.get(id), page: u.page });
    quotesOf.set(u.node, list);
  }
}
for (const n of [...nodes.values()]) for (const r of n.relations ?? []) get(r.node);
const relations = [];
const namesOf = (n) => (n.names ?? []).map((x) => x.name).slice(0, 20);
const shown = (...ids) => [...new Set(ids)].flatMap((id) => quotesOf.get(id) ?? []);
for (const n of nodes.values()) {
  const own = namesOf(n);
  own.forEach((a, i) => own.slice(i + 1).forEach((b) => relations.push({ a, b, relation: "equivalent", quotes: shown(n.id) })));
  for (const r of n.relations ?? []) {
    if (r.relation === "same_family") continue;
    for (const a of own) for (const b of namesOf(get(r.node))) relations.push({ a, b, relation: r.relation, quotes: shown(n.id, r.node) });
  }
}
writeFileSync(join(out, "connections-methods.json"), JSON.stringify({ relations }, null, 1));
const all = [...quotesOf.values()].flat();
console.log(`edges ${edges.length}, method nodes ${nodes.size}, relations ${relations.length}, quotes ${all.filter((q) => q.found).length} of ${all.length} found on their page`);
