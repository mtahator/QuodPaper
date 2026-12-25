// The app under test where its web view has no DevTools protocol (WebKit: macOS, Linux): the few DevTools
// methods the page driver uses, answered through the app's test port (a build with the feature
// `test-port`: hosts/reader/src-tauri/src/test_port.rs). Mouse and keys are real events of the
// window (on Linux through X11: x11.mjs); on a Mac the shortcut key is Cmd, where a suite says Ctrl.

import { execFileSync } from "node:child_process";
import { readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { x11 } from "./x11.mjs";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** The page's size in every suite: the window of `tauri.conf.json`, which a small screen cuts. */
const SIZE = [1280, 860];

/** What each key types and its number on a Mac's keyboard. */
const KEYS = {
  Enter: ["\r", 36],
  Tab: ["\t", 48],
  " ": [" ", 49],
  Backspace: ["\u007f", 51],
  Escape: ["\u001b", 53],
  Delete: ["\uf728", 117],
  Home: ["\uf729", 115],
  End: ["\uf72b", 119],
  PageUp: ["\uf72c", 116],
  PageDown: ["\uf72d", 121],
  ArrowLeft: ["\uf702", 123],
  ArrowRight: ["\uf703", 124],
  ArrowDown: ["\uf701", 125],
  ArrowUp: ["\uf700", 126],
};
const CODES = { a: 0, s: 1, d: 2, f: 3, h: 4, g: 5, z: 6, x: 7, c: 8, v: 9, b: 11, q: 12, w: 13, e: 14, r: 15, y: 16, t: 17, "=": 24, "-": 27, 0: 29, "]": 30, o: 31, u: 32, "[": 33, i: 34, p: 35, l: 37, j: 38, k: 40, "\\": 42, ",": 43, n: 45, m: 46, ".": 47 };
export const keyOf = (key) => KEYS[key] ?? [key, CODES[key.toLowerCase()] ?? 0];

/** DevTools' modifiers with Ctrl (2) as Cmd (4). */
export const asCmd = (modifiers = 0) => (modifiers & 2 ? (modifiers & ~2) | 4 : modifiers);

// Errors of the page since the last question, kept by the page itself.
const LISTEN = `(() => {
  if (window.__test) return true;
  // As DevTools gives a value: an element is an empty object.
  const json = (v) => { try { return JSON.stringify(v); } catch { return "{}"; } };
  const T = (window.__test = { done: {}, events: [], json });
  // (DevTools does not count the notice of an observer that is told again in the next frame.)
  addEventListener("error", (e) => /^ResizeObserver loop/.test(e.message) || T.events.push(["exception", String(e.error?.stack ?? e.message)]));
  addEventListener("unhandledrejection", (e) => T.events.push(["exception", String(e.reason?.stack ?? e.reason?.message ?? e.reason)]));
  for (const type of ["error", "warn"]) {
    const was = console[type].bind(console);
    console[type] = (...a) => (T.events.push([type === "warn" ? "warning" : "error", a.map(String).join(" ")]), was(...a));
  }
  return true;
})()`;

/** One expression, not statements (those can only be run, and their last value taken). */
const isExpression = (js) => {
  try {
    return !!new Function(`return async () => (${js.trim().replace(/;$/, "")}\n);`);
  } catch {
    return false;
  }
};

/** Connect to the app's test port; `null` while nothing answers. `screen` is the X11 input of Linux. */
export async function connectWebKit(port, onEvent, screen = process.platform === "linux" ? x11() : null) {
  const ask = async (body, ms = 25_000) => {
    const r = await fetch(`http://127.0.0.1:${port}/`, { method: "POST", body: JSON.stringify(body), signal: AbortSignal.timeout(ms) });
    const text = await r.text();
    if (!r.ok) throw new Error(text);
    return text === "" ? undefined : JSON.parse(text);
  };
  // In a list: a bare word is no JSON to every web view.
  const value = async (js, ms) => (await ask({ eval: `[${js}]` }, ms))?.[0];
  try {
    if ((await value(`document.readyState !== "loading" && !!window.__TAURI_INTERNALS__`, 2000)) !== true) return null;
    await value(LISTEN);
    await ask({ size: SIZE });
    screen?.focus();
  } catch {
    return null;
  }
  let id = 0;
  const tell = (events) => {
    for (const [type, text] of events ?? []) {
      if (type === "exception") onEvent({ method: "Runtime.exceptionThrown", params: { exceptionDetails: { text } } });
      else onEvent({ method: "Runtime.consoleAPICalled", params: { type, args: [{ value: text }] } });
    }
  };
  const evaluate = async ({ expression }) => {
    await value(LISTEN);
    if (!isExpression(expression)) return { result: { result: { value: await ask({ eval: expression }) } } };
    const n = ++id;
    // The value may be a promise: the page keeps what became of it, and is asked for it.
    const started = await value(
      `(() => { (async () => (${expression.trim().replace(/;$/, "")}\n))().then((v) => (__test.done[${n}] = { v: __test.json(v) }), (e) => (__test.done[${n}] = { e: String(e?.stack ?? e?.message ?? JSON.stringify(e) ?? e) })); return "started"; })()`,
    );
    if (started !== "started") throw new Error(`the page did not take: ${expression.slice(0, 200)}`);
    for (let end = Date.now() + 180_000; ; ) {
      const said = await value(`(() => { const d = __test.done[${n}]; if (!d) return null; delete __test.done[${n}]; return { ...d, events: __test.events.splice(0) }; })()`);
      if (said) {
        tell(said.events);
        return said.e === undefined ? { result: { result: { value: said.v === undefined ? undefined : JSON.parse(said.v) } } } : { result: { exceptionDetails: { text: said.e } } };
      }
      if (Date.now() > end) throw new Error(`no answer in three minutes: ${expression.slice(0, 200)}`);
      await sleep(15);
    }
  };
  /** Wait until the window draws. On a busy computer the page can be ready a second or two before its first
   *  picture, and a person clicks on what is seen. A window that does not draw at all is said. */
  const drawn = async () => {
    const at = Date.now();
    const r = await evaluate({
      expression: `new Promise((r) => { const no = setTimeout(() => r(false), 15000); requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(no); r(true); })); })`,
    });
    if (r.result?.result?.value !== true) throw new Error("the window drew nothing for 15 seconds");
    if (Date.now() - at > 500) console.log(`(the window drew ${Date.now() - at} ms after the page was ready)`);
  };
  let down = null;
  const mouse = async ({ type, x, y, button = "left", clickCount = 1, modifiers = 0, deltaX = 0, deltaY = 0 }) => {
    if (screen) {
      if (type === "mouseWheel" || (type === "mousePressed" && clickCount === 1)) await drawn();
      await screen.mouse({ type, x, y, button, clickCount, modifiers, deltaY });
      await sleep(20);
      return {};
    }
    if (type === "mouseWheel" || (type === "mouseMoved" && !down)) {
      // A pointer that only hovers, or a wheel: as events of the page.
      const init = `{ clientX: ${x}, clientY: ${y}, bubbles: true, cancelable: true, composed: true, metaKey: ${(asCmd(modifiers) & 4) !== 0} }`;
      return evaluate({
        expression:
          type === "mouseWheel"
            ? `(() => { const e = document.elementFromPoint(${x}, ${y}); const w = new WheelEvent("wheel", { ...${init}, ctrlKey: ${(modifiers & 2) !== 0}, deltaX: ${deltaX}, deltaY: ${deltaY} });
                if (e?.dispatchEvent(w)) { let s = e; while (s && !(s.scrollHeight > s.clientHeight && /auto|scroll/.test(getComputedStyle(s).overflowY))) s = s.parentElement; s?.scrollBy(${deltaX}, ${deltaY}); } })()`
            : `(() => { const to = document.elementFromPoint(${x}, ${y}); const from = window.__test.over; const i = ${init};
                const go = (e, t, more) => e?.dispatchEvent(new (t.startsWith("pointer") ? PointerEvent : MouseEvent)(t, { ...i, pointerType: "mouse", ...more }));
                if (from !== to) {
                  for (const k of ["pointer", "mouse"]) {
                    go(from, k + "out", { relatedTarget: to });
                    for (let e = from; e; e = e.parentElement) if (!e.contains(to)) go(e, k + "leave", { bubbles: false });
                    go(to, k + "over", { relatedTarget: from });
                    for (let e = to; e; e = e.parentElement) if (!e.contains(from ?? null)) go(e, k + "enter", { bubbles: false });
                  }
                  window.__test.over = to;
                }
                go(to, "pointermove"); go(to, "mousemove"); })()`,
      });
    }
    const kind = { mousePressed: "pressed", mouseMoved: "moved", mouseReleased: "released" }[type];
    if (kind === "pressed") down = button;
    await ask({ mouse: { kind, x, y, right: (down ?? button) === "right", clicks: clickCount, modifiers: asCmd(modifiers) } });
    if (kind === "released") down = null;
    // The page's process takes it a moment later.
    await sleep(20);
    return {};
  };
  const key = async ({ type, key: k, text, modifiers = 0 }) => {
    if (screen) {
      screen.key({ type, key: k, modifiers });
      await sleep(20);
      return {};
    }
    const [types, code] = keyOf(k);
    await ask({ key: { down: type !== "keyUp", types: text && k.length === 1 ? text : types, code, modifiers: asCmd(modifiers) } });
    await sleep(20);
    return {};
  };
  const resize = async (width, height) => {
    await ask({ size: [width, height] });
    return {};
  };
  const methods = {
    "Runtime.enable": async () => ({}),
    "Runtime.evaluate": evaluate,
    "Input.dispatchMouseEvent": mouse,
    "Input.dispatchKeyEvent": key,
    "Input.insertText": ({ text }) => evaluate({ expression: `document.execCommand("insertText", false, ${JSON.stringify(text)})` }),
    "Emulation.setDeviceMetricsOverride": ({ width, height }) => resize(width, height),
    "Emulation.clearDeviceMetricsOverride": () => resize(...SIZE),
    "Page.captureScreenshot": async () => {
      const file = join(tmpdir(), `quodpaper-${process.pid}.png`);
      if (screen) {
        await drawn();
        screen.picture(file);
      } else execFileSync("/usr/sbin/screencapture", ["-x", file]);
      const data = readFileSync(file).toString("base64");
      rmSync(file);
      return { result: { data } };
    },
  };
  return async (method, params = {}) => {
    try {
      const f = methods[method];
      return f ? await f(params) : { error: { message: `${method} is not known on this system` } };
    } catch (e) {
      // A suite does not look at what a click answers.
      if (method.startsWith("Input.")) tell([["exception", `${method}: ${e?.message ?? e}`]]);
      return { error: { message: String(e?.message ?? e) } };
    }
  };
}
