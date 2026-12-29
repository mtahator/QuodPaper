// The page driver: what a suite does with the app's window, on top of the DevTools protocol.

import { writeFileSync } from "node:fs";
import { join } from "node:path";

import { sleep } from "./app.mjs";

/** Wait until a value of the page is the same for 600 ms (a scroll bar appears, a scroll ends). */
export async function settled(s, expression) {
  let [last, same] = [null, 0];
  for (let i = 0; i < 40 && same < 3; i++) {
    const now = JSON.stringify(await s.js(expression));
    same = now === last ? same + 1 : 0;
    last = now;
    await sleep(200);
  }
  return JSON.parse(last);
}

/** The session of one started app (`conn` of `startApp`); screenshots go to `out`. */
export function driver(conn, out) {
  const { app, ws, send, mac = false, webkit = false } = conn;
  /** The value of an expression in the page; `{ error }` when it throws. */
  const js = async (expr) => {
    const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
    if (r.error) return { error: r.error.message };
    if (r.result?.exceptionDetails) return { error: r.result.exceptionDetails.exception?.description ?? r.result.exceptionDetails.text };
    return r.result?.result?.value;
  };
  /** Ask until the value is truthy and no error; `null` after `ms`. */
  const until = async (expr, ms = 15000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const v = await js(expr);
      if (v && !v.error) return v;
      await sleep(50);
    }
    return null;
  };
  const shot = async (name) => {
    const r = await send("Page.captureScreenshot", { format: "png" });
    if (r.result?.data) writeFileSync(join(out, name), Buffer.from(r.result.data, "base64"));
  };

  // Keys. `key` and `scrollerKey` are events the app's handlers see; `press` is a real key of the
  // browser, so its own action (typing, moving the caret) follows.
  const keyOn = (target, k, mods = {}) =>
    js(`${target}.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, ctrlKey: ${!!mods.ctrl && !mac}, metaKey: ${!!mods.ctrl && mac}, altKey: ${!!mods.alt}, shiftKey: ${!!mods.shift}, bubbles: true }))`);
  const key = (k, mods) => keyOn("window", k, mods);
  const scrollerKey = (k, mods) => keyOn(`document.querySelector(".pane.focused .scroller")`, k, mods);
  /** `modifiers`: 1 Alt, 2 Ctrl, 4 Meta, 8 Shift. With `text` the key types it. */
  const press = async (k, code, vk, modifiers = 0, text) => {
    const base = { key: k, code, windowsVirtualKeyCode: vk, modifiers };
    await send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", ...base, ...(text ? { text } : {}) });
    await send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
  };

  // The mouse.
  const mouse = (type, x, y, extra = {}) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
  /** Where the middle of an element is, after it is scrolled into view; `null` when there is none. */
  const centre = (expr) => js(`(() => { const e = ${expr}; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  /** Click an element (an expression) with real mouse input. `move` brings the pointer there first;
   * `settle` is the wait after it. False when there is no such element. */
  const click = async (expr, { modifiers = 0, move = false, settle = 120 } = {}) => {
    const p = await centre(expr);
    if (!p) return false;
    if (move) await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: p.x, y: p.y, modifiers });
    await mouse("mousePressed", p.x, p.y, { modifiers });
    await mouse("mouseReleased", p.x, p.y, { modifiers });
    await sleep(settle);
    return true;
  };

  /** A bus call from the page, as the UI makes it. */
  const call = (command, input) => js(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: ${JSON.stringify(command)}, input: ${JSON.stringify(input)}, deadlineMs: null, approved: [] })`);

  /** Choose a theme the way a user does: the theme button, then the menu item. */
  const theme = (label) =>
    js(`(() => { document.querySelector('.topbar [aria-label^="Theme"]').click(); const it = [...document.querySelectorAll(".ep-menu button, .ep-menu-item")].find((b) => b.textContent.trim().toLowerCase() === ${JSON.stringify(label.toLowerCase())}); it?.click(); return !!it; })()`);

  /** Select the words `from`..`to` of the focused pane's text layer (of `page`, when given; only
   * spans with at least `minLength` characters), and let the app see the mouse go up. */
  const selectText = ({ from, to, page, minLength = 0, mouseup = true }) => {
    const spans = page === undefined ? ".pane.focused .text-layer span" : `.pane.focused .page[data-page='${page}'] .text-layer span`;
    return js(`(() => {
      const words = [...document.querySelectorAll(${JSON.stringify(spans)})].filter((e) => e.textContent.trim().length >= ${minLength}).slice(${from}, ${to});
      if (!words.length) return false;
      const r = document.createRange(); r.setStartBefore(words[0]); r.setEndAfter(words.at(-1));
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      if (${mouseup}) document.querySelector(".pane.focused .scroller").dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
      return true;
    })()`);
  };

  /** Add a PDF to the library, as *Add file* does; the paper. */
  const addPaper = (path) => js(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.add_file", input: { path: ${JSON.stringify(path)} }, deadlineMs: null, approved: [] }).then((a) => a.paper)`);
  /** Open a paper of the library by its title, from the Library view. */
  const openFromLibrary = async (title) => {
    await js(`document.querySelector('.topbar [aria-label^="Library"]').click()`);
    // The list may first show what it knew; a paper just added comes a moment later.
    const row = `[...document.querySelectorAll(".library-view .paper-open")].find((b) => b.querySelector(".paper-title")?.textContent === ${JSON.stringify(title)})`;
    await until(`${row} ? true : null`, 8000);
    await js(`${row}?.click()`);
  };

  /** Close the first-run setup (shell/Setup.tsx), which covers a new profile. `quick` stops
   * waiting for it as soon as the app's top bar is there: both are drawn at once. */
  const skipSetup = async (quick = false) => {
    await js(`(() => { try { localStorage.setItem("ep.setup-done", "true"); } catch {} })()`);
    if (await until(`document.querySelector(${JSON.stringify(quick ? ".setup-skip, .topbar" : ".setup-skip")}) ? true : null`, 2000)) await js(`document.querySelector(".setup-skip")?.click()`);
  };

  return { app, ws, port: conn.port, send, mac, webkit, close: conn.close, js, until, shot, key, scrollerKey, press, mouse, centre, click, call, theme, selectText, addPaper, openFromLibrary, skipSetup };
}
