// What the suites and tools rest on that needs no app: budgets, sources, the fixtures tool.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

import { judgePerf, judgeSpeed, middle } from "../lib/budgets.mjs";
import { standInModel } from "../lib/model.mjs";
import { densePdf, madeUpPdf } from "../lib/papers.mjs";

const e2e = resolve(import.meta.dirname, "..");
const sources = () =>
  [e2e, join(e2e, "lib")].flatMap((dir) => readdirSync(dir).filter((f) => f.endsWith(".mjs")).map((f) => join(dir, f)));

test("every_script_parses", () => {
  for (const file of sources()) execFileSync(process.execPath, ["--check", file]);
});

// `\s` in a template literal is the letter s: page code written there needs `\\s`. Templates are
// followed by their backticks, comment lines left out.
test("no_pattern_loses_its_backslash_in_page_code", () => {
  const wrong = [];
  for (const file of sources()) {
    let open = false;
    readFileSync(file, "utf8").split("\n").forEach((line, i) => {
      if (/^\s*(\/\/|\*|\/\*)/.test(line)) return;
      // The parts of the line between unescaped backticks, every second one inside a template.
      line.split(/(?<!\\)`/).forEach((part, n) => {
        if (n > 0) open = !open;
        // What is interpolated (`${…}`) is code of the script itself, not text of the template.
        if (open && /(?<!\\)(\\\\)*\\[sdwbSDWB]/.test(part.replace(/\$\{[^}]*\}/g, ""))) wrong.push(`${file}:${i + 1}`);
      });
    });
    assert.equal(open, false, `${file}: a template is left open`);
  }
  assert.deepEqual(wrong, []);
});

// Outside page code, `"\\n"` is a backslash and an n: a check looking for it can never fail.
test("a_newline_is_looked_for_as_a_newline", () => {
  const wrong = sources().filter((file) => readFileSync(file, "utf8").includes(`!copied.includes("\\\\n")`));
  assert.deepEqual(wrong, []);
});

test("a_measurement_that_failed_is_over_budget", () => {
  const good = { pages: 31, scroll_steps: 40, first_page_ms: 200, longest_task_ms: 60, canvas_mb: 40, js_heap_mb: 60, flick_over_50ms_pct: 1, drawn_by: "pdfium" };
  const all = (v) => [v.measured, v.first_page, v.long_tasks, v.frames, v.memory];
  assert.deepEqual(all(judgePerf(good)), [true, true, true, true, true]);
  for (const broken of [undefined, { error: "x" }, { ...good, js_heap_mb: null }, { ...good, longest_task_ms: null }, { ...good, first_page_ms: null }, { ...good, scroll_steps: 0 }, { ...good, drawn_by: "nothing" }]) {
    assert.deepEqual(all(judgePerf(broken)), [false, false, false, false, false], JSON.stringify(broken));
  }
  assert.equal(judgePerf({ ...good, longest_task_ms: 101 }).long_tasks, false);
  assert.equal(judgePerf({ ...good, flick_over_50ms_pct: 21 }).frames, false);
  assert.equal(judgePerf({ ...good, first_page_ms: 1200 }).first_page, false);
  assert.equal(judgePerf({ ...good, js_heap_mb: 120 }).memory, false);
  assert.equal(judgePerf({ ...good, pages: 286, js_heap_mb: 400 }).memory, true, "the budget is for about 30 pages");
});

test("the_fixtures_tool_carries_the_quotes_of_the_methods", { skip: process.platform === "win32" && "the stand-in ep is a script" }, () => {
  const work = mkdtempSync(join(tmpdir(), "ep-tool-"));
  try {
    const root = join(work, "repo");
    mkdirSync(join(root, "e2e"), { recursive: true });
    mkdirSync(join(root, ".fixtures/papers"), { recursive: true });
    writeFileSync(join(root, ".fixtures/papers/a.pdf"), "");
    writeFileSync(join(root, "e2e/connections-fixtures.mjs"), readFileSync(join(e2e, "connections-fixtures.mjs")));
    const ep = join(work, "ep");
    writeFileSync(ep, `#!${process.execPath}
const [verb, cmd, input] = process.argv.slice(2);
const i = input ? JSON.parse(input) : null;
const answer = {
  "workspace.list_papers": () => [{ id: "p", original_name: "a.pdf", file: {} }],
  "connections.profile_library": () => [{ vectors: 1 }],
  "connections.graph": () => ({ edges: [] }),
  "connections.methods": () => [{ node: "n", name_here: "kriging", page: 1, quote: "we use Gaussian process regression" }, { node: "n", name_here: "kriging", page: 2, quote: "never written there" }],
  "connections.method": () => ({ id: "n", names: [{ name: "kriging" }, { name: "Gaussian process regression" }], relations: [] }),
  "document.text": () => ({ text: i.page === 1 ? "Here we use Gauss-\\nian process regres\\u00adsion." : "Other words." }),
}[cmd];
console.log(JSON.stringify(answer()));
`);
    chmodSync(ep, 0o755);
    const r = spawnSync(process.execPath, [join(root, "e2e/connections-fixtures.mjs"), ep, work, "--out", join(work, "out")], { encoding: "utf8" });
    assert.equal(r.status, 0, r.stderr);
    const { relations } = JSON.parse(readFileSync(join(work, "out/connections-methods.json"), "utf8"));
    assert.deepEqual(relations[0].quotes.map((q) => [q.page, q.found]), [[1, true], [2, false]]);
    assert.match(r.stdout, /quotes 1 of 2 found/);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

test("a_step_that_was_not_measured_is_too_slow", () => {
  assert.equal(middle([300, 100, 200]), 200);
  assert.equal(middle([100, null, 200]), null);
  assert.equal(judgeSpeed("library_clicks", 60), true);
  for (const ms of [null, undefined, NaN, 5000]) assert.equal(judgeSpeed("library_clicks", ms), false, String(ms));
  assert.equal(judgeSpeed("a step nobody has a budget for", 1), false);
});

test("the_stand_in_model_uses_up_its_room_with_thinking", async () => {
  const model = await standInModel({ thinks: 200, answer: () => "The error is small [1]." });
  const ask = async (max_tokens) => {
    const r = await fetch(`${model.address}/v1/chat/completions`, { method: "POST", body: JSON.stringify({ messages: [{ role: "user", content: "q" }], max_tokens }) });
    const events = (await r.text()).split("\n\n").filter((l) => l.startsWith("data: {")).map((l) => JSON.parse(l.slice(6)));
    return { text: events.map((e) => e.choices[0].delta.content ?? "").join(""), end: events.at(-1).choices[0].finish_reason };
  };
  try {
    assert.deepEqual(await ask(80), { text: "", end: "length" });
    assert.deepEqual(await ask(2000), { text: "The error is small [1].", end: "stop" });
    assert.equal(model.asked.length, 2);
  } finally {
    model.close();
  }
});

test("a_made_up_paper_is_the_same_every_time", () => {
  assert.ok(madeUpPdf(3).equals(madeUpPdf(3)));
  assert.ok(!madeUpPdf(3).equals(madeUpPdf(4)));
});
