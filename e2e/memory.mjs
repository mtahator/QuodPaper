// How much memory the app takes with a language model on the processor (a computer with little
// memory and no graphics card).
//
//   EP_LLM_DIR=<folder with one GGUF> EP_MODELS_DIR=<page models> node e2e/memory.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Two papers are open and indexed; the graphics card is turned off; questions are asked with the page
// models on. Every half second the memory of the app, its web view and its model servers is added up:
// `private` (theirs alone) and `resident` (in memory now, with the model file; pages the processes
// share are counted for each, so the truth is a little lower). Windows only.

import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

import { launch, sleep } from "./lib.mjs";

const [exe, scratch, out] = process.argv.slice(2);
const root = resolve(import.meta.dirname, "..");
const papers = ["arxiv-2111.12066v2.pdf", "arxiv-2311.07440v2.pdf"].map((f) => join(root, ".fixtures/papers", f));
const QUESTIONS = [
  "Which architecture do the authors start from to learn control-oriented models of real systems?",
  "What is the MAE of PhysNet for the hidden state in Table 2?",
  "How much training data do the physics informed networks need compared with other networks?",
];
mkdirSync(out, { recursive: true });
const data = join(scratch, "memory");
for (const d of [data, `${data}-webview`]) rmSync(d, { recursive: true, force: true });

/** Memory of the process `pid` and all below it, twice a second. */
function watch(pid) {
  const script = `while ($true) {
    $all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,WorkingSetSize,PrivatePageCount
    $ids = [System.Collections.Generic.HashSet[uint32]]::new(); [void]$ids.Add(${pid})
    do { $n = $ids.Count; foreach ($p in $all) { if ($ids.Contains($p.ParentProcessId)) { [void]$ids.Add($p.ProcessId) } } } while ($ids.Count -gt $n)
    $l = foreach ($p in $all) { if ($ids.Contains($p.ProcessId)) { [pscustomobject]@{ n = $p.Name; r = $p.WorkingSetSize; p = $p.PrivatePageCount } } }
    ConvertTo-Json -Compress -InputObject @($l)
    Start-Sleep -Milliseconds 500 }`;
  const ps = spawn("pwsh", ["-NoProfile", "-Command", script], { stdio: ["ignore", "pipe", "ignore"] });
  const seen = { phase: "start", most: {} };
  let rest = "";
  ps.stdout.on("data", (d) => {
    const lines = (rest + d).split("\n");
    rest = lines.pop();
    for (const line of lines) {
      if (!line.trim()) continue;
      const l = JSON.parse(line);
      const sum = (k, of = l) => Math.round(of.reduce((a, x) => a + x[k], 0) / 2 ** 20);
      const now = { resident: sum("r"), private: sum("p"), servers: sum("r", l.filter((x) => /llama/i.test(x.n))) };
      const most = (seen.most[seen.phase] ??= { ...now });
      for (const k of Object.keys(now)) most[k] = Math.max(most[k], now[k]);
    }
  });
  return { seen, stop: () => ps.kill() };
}

const s = await launch({ exe, args: papers, data, webview: `${data}-webview`, port: 9361, out, consoleLog: [] });
const memory = watch(s.app.pid);
const report = { model: null, answers: [] };
let ok = true;
try {
  await s.until(`document.querySelector(".pane.focused img.page-canvas")`, 20000);
  report.gpu = (await s.call("inference.choose", { use_gpu: false }))?.use_gpu;
  memory.seen.phase = "indexing";
  const index = await s.until(
    `(async () => { const l = await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "knowledge.index_status", input: { scope: null }, deadlineMs: null, approved: [] }); return l?.length >= 2 && l.every((x) => x.passages > 5) ? l.map((x) => x.paper) : null; })()`,
    120000,
  );
  memory.seen.phase = "questions";
  for (const question of QUESTIONS) {
    const t0 = Date.now();
    const t = await s.call("orchestration.chat", { question, scope: { papers: index }, outside: false, web: false, mode: "facts" });
    report.answers.push({ question, status: t?.status ?? t?.error, answer: t?.answer, pages: t?.cites?.map((c) => c.page), seconds: Math.round((Date.now() - t0) / 100) / 10 });
    report.model = t?.model ?? report.model;
  }
  const state = await s.call("inference.status", null);
  report.place = state?.place;
  report.backend = state?.backend;
  await sleep(1000);
  ok = report.gpu === false && report.answers.every((a) => a.answer) && report.model;
} finally {
  report.most_mb = memory.seen.most;
  memory.stop();
  s.ws.close();
  s.app.kill();
}
writeFileSync(join(out, "memory.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
console.log(ok ? "PASS" : "FAIL");
process.exit(ok ? 0 : 1);
