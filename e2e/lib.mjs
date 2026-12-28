// The harness of the end-to-end suites. A suite is a file that calls `suite(…)`:
//
//   node e2e/<name>.mjs <reader.exe> <scratch-dir> <out-dir>
//
//   await suite("name", async (t) => {
//     const s = await t.launch({ args: [t.paper("arxiv-2111.12066v2.pdf")] });
//     t.check(name, await s.until(`…`), { seen });
//   });
//
// The harness reads the arguments, gives the suite clean folders of its own, starts the app,
// collects the checks, closes every app it started and writes `<out-dir>/<name>.json`. It exits
// non-zero when a check failed, when anything threw, when the page had an uncaught exception, or
// when no check ran at all. The page driver is in `lib/page.mjs`.

import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

import { freePort, sleep, startApp } from "./lib/app.mjs";
import { driver, settled } from "./lib/page.mjs";

export { settled, sleep };

const ROOT = resolve(import.meta.dirname, "..");
const USAGE = "<reader.exe> <scratch-dir> <out-dir>";
const plain = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

/** Add one result of a check to the report. A name checked more than once is ok only if every
 * time was; its details are merged, `cases` counts them and `failed` keeps the failing ones. */
export function record(report, name, ok, detail) {
  const before = report[name];
  const fields = plain(detail) ? detail : detail === undefined ? {} : { detail };
  const failed = [...(before?.failed ?? []), ...(ok || detail === undefined ? [] : [detail])];
  report[name] = { ...before, ...fields, ok: (before?.ok ?? true) && !!ok, ...(before ? { cases: (before.cases ?? 1) + 1 } : {}), ...(failed.length ? { failed } : {}) };
}

/** Run a suite; see the top of this file. `options.outOptional`: the third argument may be left out
 * (`<scratch-dir>/out` then). Further arguments are `t.args`. */
export async function suite(name, options, run) {
  if (typeof options === "function") [options, run] = [{}, options];
  let [exe, scratch, out, ...args] = process.argv.slice(2);
  if (!exe || !scratch || (!out && !options.outOptional)) {
    console.error(`usage: node e2e/${name}.mjs ${USAGE}`);
    process.exit(2);
  }
  out = resolve(out ?? join(scratch, "out"));
  scratch = resolve(scratch);
  if (existsSync(exe)) exe = resolve(exe);
  // Clean at every run; only this folder of the scratch folder is ever removed.
  const work = join(scratch, `e2e-${name}`);
  rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  mkdirSync(work, { recursive: true });
  mkdirSync(out, { recursive: true });

  const report = {};
  const failures = [];
  const consoleLog = [];
  const checks = new Set();
  const children = new Set();
  const sessions = new Set();
  // One port for one web-view folder: WebView2 refuses a folder that a lingering browser process
  // holds with other arguments.
  const ports = new Map();
  const fail = (label) => {
    if (!failures.includes(label)) failures.push(label);
  };
  const crashed = (label, e, key = label === "error" || label === "exception" ? "error" : `${label}_error`) => {
    report[key] = String(e?.stack ?? e);
    fail(label);
  };
  const onEvent = (msg) => {
    if (msg.method === "Runtime.exceptionThrown") {
      consoleLog.push(`exception: ${(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text).slice(0, 300)}`);
    } else if (msg.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(msg.params.type)) {
      const text = msg.params.args.map((a) => a.value ?? a.description).join(" ");
      // A suite reloads the page while the app still answers it: no fault of the app.
      const reloaded = text.startsWith("[TAURI] Couldn't find callback id");
      if (!text.startsWith("IPC custom protocol") && !reloaded) consoleLog.push(`${msg.params.type}: ${text.slice(0, 300)}`);
    }
  };
  /** Close the sessions, with a last picture of each when something failed. */
  const closeAll = async (which) => {
    for (const s of which) {
      if (failures.length) await Promise.race([s.shot(`${name}-failure-${s.number}.png`).catch(() => {}), sleep(3000)]);
      await s.close();
    }
  };

  let started = 0;
  const t = {
    name,
    exe,
    scratch,
    out,
    args,
    root: ROOT,
    report,
    consoleLog,
    failures,
    check(check, ok, detail) {
      checks.add(check);
      record(report, check, ok, detail);
      if (!ok) fail(check);
    },
    /** A folder of this run, not there before the run. */
    dir: (label) => join(work, label),
    /** A file of the repository; an error that says what to do when it is not there. */
    file(...parts) {
      const path = join(ROOT, ...parts);
      if (!existsSync(path)) throw new Error(`${path} is not there${parts[0] === ".fixtures" ? " (cargo xtask fetch-fixtures)" : ""}`);
      return path;
    },
    /** A downloaded fixture paper (.fixtures/papers). */
    paper: (file) => t.file(".fixtures/papers", file),
    /** A document of the repository (fixtures/documents). */
    document: (file) => t.file("fixtures/documents", file),
    /** Start the app. `setup: true` leaves the first-run setup open, `quickSetup` does not wait for
     * one that is not there, `browserArgs` are added to the web view's. */
    async launch({ args = [], data = t.dir("data"), webview = t.dir("webview"), setup = false, quickSetup = false, browserArgs } = {}) {
      if (!ports.has(webview)) ports.set(webview, await freePort());
      const conn = await startApp({ exe, args, data, webview, port: ports.get(webview), browserArgs, children, onEvent });
      const s = driver(conn, out);
      s.number = ++started;
      const close = s.close;
      s.close = async () => {
        sessions.delete(s);
        await close();
      };
      sessions.add(s);
      if (!setup) await s.skipSetup(quickSetup);
      return s;
    },
    /** A part of the run that may fail by itself: the parts after it still run. Apps it started are
     * closed when it ends. A failure is listed as `label`, the error kept under `errorKey`. */
    async phase(label, body, errorKey) {
      const before = new Set(sessions);
      try {
        await body();
      } catch (e) {
        crashed(label, e, errorKey);
      } finally {
        await closeAll([...sessions].filter((s) => !before.has(s)));
      }
    },
  };

  let done = false;
  const finish = async () => {
    if (done) return;
    done = true;
    await closeAll([...sessions]);
    if (consoleLog.some((l) => l.startsWith("exception: "))) fail("page_exception");
    if (checks.size === 0) fail("no_checks");
    report.console = consoleLog;
    report.failures = failures;
    const json = JSON.stringify(report, null, 2);
    writeFileSync(join(out, `${name}.json`), json);
    const lines = [...checks].map((c) => {
      const r = report[c];
      if (r.ok) return `ok   ${c}`;
      const which = (r.failed ?? []).slice(0, 400).map((x) => `\n       ${typeof x === "string" ? x : JSON.stringify(x)}`);
      return `FAIL ${c}: ${(r.failed ?? []).length || 1} of ${r.cases ?? 1}${which.join("")}`;
    });
    const verdict = failures.length === 0 ? "PASS" : `FAIL: ${failures.join(", ")}`;
    const code = failures.length === 0 ? 0 : 1;
    process.stdout.write(`${json}\n${lines.join("\n")}\n${verdict}\n`, () => process.exit(code));
  };

  const killAll = () => {
    for (const child of children) child.kill();
  };
  process.on("exit", killAll);
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => process.exit(1));
  // Anything thrown outside the suite's own flow (a listener, a forgotten promise) fails it.
  for (const event of ["uncaughtException", "unhandledRejection"]) {
    process.on(event, (e) => {
      crashed("error", e);
      void finish();
    });
  }

  try {
    await run(t);
  } catch (e) {
    crashed("error", e);
  }
  await finish();
}
