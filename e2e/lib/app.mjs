// The app under test as a process: start it with a private data folder and a DevTools port, speak
// the DevTools protocol to its page, and end it in every case. On a Mac and on Linux the app's test port stands in
// for DevTools (webkit.mjs).

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, rmSync, symlinkSync } from "node:fs";
import { createServer } from "node:net";
import { join, resolve } from "node:path";

import { connectWebKit } from "./webkit.mjs";

/** Whether the suites run on a Mac: its shortcut key is Cmd. */
export const MAC = process.platform === "darwin";
/** Whether the app's web view is WebKit, which has no DevTools protocol (on Linux a stand-in app of the harness's tests may). */
const WEBKIT = MAC || process.platform === "linux";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** A port nobody listens on now. */
export const freePort = () =>
  new Promise((done, failed) => {
    const server = createServer().once("error", failed).listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });

/** The layout model of `shared` in a folder of the run's own, beside its data: choices of language
 * models are kept beside the models, and a test neither uses nor changes those of a person. */
function ownModels(shared, data) {
  const own = `${resolve(data)}-models`;
  mkdirSync(own, { recursive: true });
  // A run that begins anew has no choices.
  if (!existsSync(data)) for (const f of readdirSync(own)) if (f.endsWith(".json")) rmSync(join(own, f));
  const [from, link] = [join(resolve(shared), "egret-medium"), join(own, "egret-medium")];
  if (existsSync(from) && !existsSync(link)) symlinkSync(from, link, "junction");
  return own;
}

const gone = (child) => child.exitCode !== null || child.signalCode !== null || child.pid === undefined;

/** End the process and wait until it is gone. */
async function end(child) {
  if (gone(child)) return;
  const ended = new Promise((r) => child.once("exit", r));
  child.kill();
  await Promise.race([ended, sleep(5000)]);
  if (!gone(child)) child.kill("SIGKILL");
}

/** The pages the web view shows, with their addresses: also those of its own windows. */
export async function shownPages(port) {
  return (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(1000) })).json();
}

/** Ask one of `shownPages` for the value of an expression. */
export async function askPage(page, expression) {
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  try {
    return await new Promise((answer, refused) => {
      ws.addEventListener("open", () => ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, returnByValue: true } })));
      ws.addEventListener("message", (m) => {
        const msg = JSON.parse(m.data);
        if (msg.id === 1) answer(msg.result?.result?.value);
      });
      ws.addEventListener("close", () => answer(undefined));
      ws.addEventListener("error", () => refused(new Error("the DevTools connection was refused")));
    });
  } finally {
    ws.close();
  }
}

/** Start the app and connect to its page. `children` holds every process not yet seen to end, so
 * the caller can kill them should the script end in any other way. `onEvent` gets every DevTools
 * event. */
export async function startApp({ exe, args, data, webview, port, browserArgs = "", children, onEvent }) {
  const shared = process.env.EP_MODELS_DIR;
  const models = shared ? { EP_MODELS_DIR: ownModels(shared, data) } : {};
  // On Linux the web view keeps its own data (which panels are open) in the user's folders.
  const own = process.platform === "linux" ? { XDG_DATA_HOME: resolve(webview), XDG_CACHE_HOME: resolve(webview, "cache") } : {};
  const app = spawn(exe, args, {
    // Absolute: the web view takes a relative folder from the program's place, where no test clears it.
    env: { ...process.env, ...models, ...own, EP_DATA_DIR: resolve(data), EP_TEST_PORT: String(port), WEBVIEW2_USER_DATA_FOLDER: resolve(webview), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} ${browserArgs}`.trim() },
    stdio: "ignore",
  });
  children.add(app);
  app.once("exit", () => children.delete(app));
  let failed = null;
  app.on("error", (e) => (failed = e));
  try {
    // A program that cannot be started has no pid, and says why a moment later.
    if (app.pid === undefined && !failed) await new Promise((r) => app.once("error", r));
    let target;
    let webkit;
    // A first start on a busy computer takes its time; an app that ended is seen at once.
    const until = Date.now() + 60_000;
    while (!target && !webkit && Date.now() < until) {
      if (failed) throw new Error(`the app did not start: ${failed.message}`);
      if (gone(app)) throw new Error(`the app ended before it showed a page (exit ${app.exitCode ?? app.signalCode})`);
      if (!MAC) {
        try {
          target = (await shownPages(port)).find((t) => t.type === "page");
        } catch {}
      }
      if (WEBKIT && !target) webkit = await connectWebKit(port, onEvent);
      if (!target && !webkit) await sleep(50);
    }
    if (webkit) return { app, send: webkit, mac: MAC, webkit: true, close: () => end(app) };
    if (!target) throw new Error("no DevTools page");
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((open, refused) => {
      ws.addEventListener("open", open);
      ws.addEventListener("error", () => refused(new Error("the DevTools connection was refused")));
    });
    let id = 0;
    const pending = new Map();
    ws.addEventListener("message", (m) => {
      const msg = JSON.parse(m.data);
      if (msg.id && pending.has(msg.id)) {
        pending.get(msg.id)(msg);
        pending.delete(msg.id);
      } else if (msg.method) onEvent(msg);
    });
    // A question nobody can answer any more is answered with an error, not waited for.
    const dropped = { error: { message: "the app is gone" } };
    ws.addEventListener("close", () => {
      for (const answer of pending.values()) answer(dropped);
      pending.clear();
    });
    const send = (method, params = {}) =>
      new Promise((r) => {
        if (ws.readyState !== WebSocket.OPEN) return r(dropped);
        const i = ++id;
        pending.set(i, r);
        ws.send(JSON.stringify({ id: i, method, params }));
      });
    const close = async () => {
      ws.close();
      await end(app);
    };
    await send("Runtime.enable");
    return { app, ws, send, close, port };
  } catch (e) {
    await end(app);
    throw e;
  }
}
