// The harness itself, run for real: its suites start a stand-in app (the Chromium of this computer
// behind the app's environment variables) on a small page. Run with `node --test`.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { pathToFileURL } from "node:url";

import { record } from "../lib.mjs";

const chromium = [process.env.EP_CHROMIUM, "/opt/pw-browsers/chromium", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/google-chrome"].find((p) => p && existsSync(p));
const skip = process.platform === "win32" ? "the stand-in app is a shell script" : !chromium && "no Chromium found (set EP_CHROMIUM to one)";

const work = mkdtempSync(join(tmpdir(), "ep-suite-"));
after(() => rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));

const page = join(work, "page.html");
writeFileSync(page, `<!doctype html><meta charset="utf-8">
<header class="topbar"><button aria-label="Theme" onclick="menu.hidden = false">t</button></header>
<div class="ep-menu" id="menu" hidden><button onclick="document.body.dataset.theme = this.textContent">Dark</button></div>
<button id="go" onclick="this.dataset.clicked = 'yes'">go</button><input id="field">
<div class="pane focused"><div class="scroller"><div class="page" data-page="1"><div class="text-layer"><span data-page="1">alpha </span><span data-page="1">beta </span><span data-page="1">gamma</span></div></div></div></div>`);

const app = join(work, "app.sh");
writeFileSync(app, `#!/bin/sh
exec "${chromium}" --headless=new --no-sandbox --disable-gpu --disable-background-networking --disable-component-update --no-first-run --host-resolver-rules="MAP * ~NOTFOUND, EXCLUDE 127.0.0.1" $WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS --user-data-dir="$WEBVIEW2_USER_DATA_FOLDER" "${pathToFileURL(page)}"
`);
chmodSync(app, 0o755);

const alive = (pid) => {
  try {
    return process.kill(pid, 0);
  } catch {
    return false;
  }
};

/** Run a suite with this body against the stand-in app. */
function run(name, body) {
  const file = join(work, `${name}.mjs`);
  const pid = join(work, `${name}.pid`);
  const out = join(work, `${name}-out`);
  writeFileSync(file, `import { writeFileSync } from "node:fs";
import { sleep, suite } from ${JSON.stringify(pathToFileURL(join(import.meta.dirname, "../lib.mjs")).href)};
await suite(${JSON.stringify(name)}, async (t) => {
  const s = await t.launch();
  writeFileSync(${JSON.stringify(pid)}, String(s.app.pid));
  await s.until("document.querySelector('.topbar') ? true : null");
${body}
});
`);
  const r = spawnSync(process.execPath, [file, app, join(work, `${name}-scratch`), out], { encoding: "utf8", timeout: 60_000 });
  const report = existsSync(join(out, `${name}.json`)) ? JSON.parse(readFileSync(join(out, `${name}.json`), "utf8")) : null;
  const closed = existsSync(pid) && !alive(Number(readFileSync(pid, "utf8")));
  return { code: r.status, stdout: r.stdout, stderr: r.stderr, report, closed, out };
}

test("a_passing_suite_exits_zero_and_closes_the_app", { skip }, () => {
  const r = run("fake_pass", `
  t.check("fake_reads_the_page", (await s.js("1 + 1")) === 2);
  t.check("fake_click", (await s.click("document.querySelector('#go')")) && (await s.js("document.querySelector('#go').dataset.clicked")) === "yes");
  await s.js("document.querySelector('#field').focus()");
  await s.press("a", "KeyA", 65, 0, "a");
  t.check("fake_press_types", (await s.js("document.querySelector('#field').value")) === "a");
  await s.theme("Dark");
  t.check("fake_theme", (await s.js("document.body.dataset.theme")) === "Dark");
  await s.selectText({ from: 0, to: 2, page: 1 });
  t.check("fake_selection", (await s.js("getSelection().toString()")) === "alpha beta ");
  await s.shot("fake.png");
  console.error("a warning is reported, not failed");
  await s.js("console.warn('fake warning'), true");
  await sleep(200);`);
  assert.equal(r.code, 0, r.stdout + r.stderr);
  assert.ok(r.closed, "the app is closed");
  assert.ok(existsSync(join(r.out, "fake.png")));
  assert.match(r.report.console.join("\n"), /warning: fake warning/);
  assert.match(r.stdout, /\nPASS\n$/);
});

test("a_failed_check_fails_the_run", { skip }, () => {
  const r = run("fake_fail", `
  t.check("fake_no", false, { why: "made to fail" });`);
  assert.equal(r.code, 1, r.stdout + r.stderr);
  assert.ok(r.closed);
  assert.deepEqual(r.report.failures, ["fake_no"]);
  assert.equal(r.report.fake_no.ok, false);
});

test("a_thrown_error_fails_the_run_and_closes_the_app", { skip }, () => {
  const r = run("fake_throw", `
  t.check("fake_before", true);
  throw new Error("made to throw");`);
  assert.equal(r.code, 1, r.stdout + r.stderr);
  assert.ok(r.closed);
  assert.match(r.report.error, /made to throw/);
});

test("an_error_outside_the_flow_fails_the_run", { skip }, () => {
  const r = run("fake_stray", `
  t.check("fake_before", true);
  setTimeout(() => { throw new Error("stray"); }, 10);
  await sleep(5000);`);
  assert.equal(r.code, 1, r.stdout + r.stderr);
  assert.ok(r.closed);
  assert.match(r.report.error, /stray/);
});

test("an_uncaught_exception_of_the_page_fails_the_run", { skip }, () => {
  const r = run("fake_page", `
  await s.js("setTimeout(() => { throw new Error('boom in the page'); }, 0), true");
  await sleep(300);
  t.check("fake_all_fine", true);`);
  assert.equal(r.code, 1, r.stdout + r.stderr);
  assert.ok(r.closed);
  assert.deepEqual(r.report.failures, ["page_exception"]);
  assert.match(r.report.console.join("\n"), /boom in the page/);
});

test("a_run_without_a_check_fails", { skip }, () => {
  const r = run("fake_empty", "");
  assert.equal(r.code, 1, r.stdout + r.stderr);
  assert.deepEqual(r.report.failures, ["no_checks"]);
});

test("a_failing_phase_leaves_the_next_one_to_run", { skip }, () => {
  const r = run("fake_phase", `
  let first;
  await t.phase("restart", async () => { first = await t.launch({ webview: t.dir("other"), data: t.dir("other-data") }); throw new Error("in the phase"); });
  t.check("fake_first_is_closed", (await first.js("1")).error !== undefined);
  t.check("fake_after", true);`);
  assert.equal(r.code, 1, r.stdout + r.stderr);
  assert.deepEqual(r.report.failures, ["restart"]);
  assert.equal(r.report.fake_first_is_closed.ok, true);
  assert.match(r.report.restart_error, /in the phase/);
});

test("an_app_that_does_not_start_fails_the_run", () => {
  const file = join(work, "fake_missing.mjs");
  writeFileSync(file, `import { suite } from ${JSON.stringify(pathToFileURL(join(import.meta.dirname, "../lib.mjs")).href)};
await suite("fake_missing", async (t) => { await t.launch(); t.check("fake_never", true); });
`);
  const r = spawnSync(process.execPath, [file, join(work, "no-such-app"), join(work, "s"), join(work, "o")], { encoding: "utf8", timeout: 60_000 });
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.match(r.stdout, /did not start/);
});

test("a_check_that_failed_once_stays_failed", () => {
  const report = {};
  record(report, "c", true, { paper_fit: 1 });
  record(report, "c", false, { manual_fit: 2 });
  record(report, "c", true, { third: 3 });
  assert.equal(report.c.ok, false);
  assert.equal(report.c.cases, 3);
  assert.deepEqual(report.c.failed, [{ manual_fit: 2 }]);
  assert.equal(report.c.paper_fit, 1);
});
