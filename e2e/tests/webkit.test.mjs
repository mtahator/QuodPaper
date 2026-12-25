// The stand-in for DevTools on a Mac (lib/webkit.mjs), against a port that runs the scripts here.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { test } from "node:test";

import { asCmd, connectWebKit, keyOf } from "../lib/webkit.mjs";

test("values, promises and errors of the page come back, and its events are told", async () => {
  globalThis.document = { readyState: "complete" };
  globalThis.window = globalThis;
  window.__TAURI_INTERNALS__ = {};
  globalThis.addEventListener ??= () => undefined;
  const input = [];
  const server = createServer(async (q, r) => {
    let body = "";
    for await (const c of q) body += c;
    const asked = JSON.parse(body);
    if (!asked.eval) return input.push(asked), r.end("null");
    try {
      r.end(JSON.stringify((0, eval)(asked.eval)) ?? "");
    } catch (e) {
      r.writeHead(500).end(String(e));
    }
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const [warn, events] = [console.warn, []];
  try {
    const send = await connectWebKit(server.address().port, (e) => events.push(e), null);
    const js = (expression) => send("Runtime.evaluate", { expression });
    assert.deepEqual(await js("1 + 1"), { result: { result: { value: 2 } } });
    assert.deepEqual(await js("new Promise((r) => setTimeout(() => r({ a: [1] }), 30));"), { result: { result: { value: { a: [1] } } } });
    assert.match((await js("nothing.here")).result.exceptionDetails.text, /nothing is not defined/);
    window.__test.events.push(["warning", "careful"]);
    await js("0");
    assert.equal(events[0].params.args[0].value, "careful");
    // Statements, and what JSON cannot hold, as DevTools answers them.
    assert.deepEqual(await js("window.two = 2; window.two"), { result: { result: { value: 2 } } });
    assert.deepEqual(await js("(() => { const e = {}; e.self = e; return e; })()"), { result: { result: { value: {} } } });
    assert.deepEqual(input[0], { size: [1280, 860] });
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "o", modifiers: 10 });
    assert.deepEqual(input[1], { key: { down: true, types: "o", code: 31, modifiers: 12 } });
    assert.match((await send("Page.printToPDF")).error.message, /not known/);
  } finally {
    console.warn = warn;
    server.close();
  }
  assert.equal(await connectWebKit(1, () => undefined, null), null);
});

test("Ctrl of a suite is Cmd on a Mac", () => {
  assert.equal(asCmd(2), 4);
  assert.equal(asCmd(10), 12);
  assert.equal(asCmd(1), 1);
  assert.deepEqual(keyOf("Escape"), ["\u001b", 53]);
});
