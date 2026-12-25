// What the page asks of the app: every bus call with its input, how long it took and whether it failed.
// The calls leave the page as requests to the IPC address, so they are watched there.

const WATCH = `(() => {
  if (window.__calls) return;
  window.__calls = [];
  const real = window.fetch;
  window.fetch = function (to, options) {
    const url = String(to?.url ?? to);
    if (!url.includes("bus_call")) return real.apply(this, arguments);
    let asked = {};
    try { const b = options?.body; asked = JSON.parse(typeof b === "string" ? b : new TextDecoder().decode(b)); } catch {}
    const call = { command: asked.command ?? "?", input: JSON.stringify(asked.input ?? null), at: performance.now(), ms: null, failed: null };
    window.__calls.push(call);
    const p = real.apply(this, arguments);
    p.then(async (r) => {
      const text = r.headers.get("Tauri-Response") === "error" ? await r.clone().text() : null;
      call.ms = performance.now() - call.at;
      call.failed = text;
    }, (e) => (call.failed = String(e)));
    return p;
  };
})()`;

/** Watch the calls of a session from now on, and from the first one after its page loads again. */
export async function watchCalls(s) {
  if (!s.webkit) {
    await s.send("Page.enable");
    await s.send("Page.addScriptToEvaluateOnNewDocument", { source: WATCH });
  }
  await s.js(WATCH);
  return {
    /** The calls since the last time, oldest first. */
    take: async () => (await s.js(`window.__calls.splice(0)`)) ?? [],
    /** How many of each command: `{ "workspace.list_papers": 2 }`. */
    count: (calls) => Object.fromEntries([...calls.reduce((m, c) => m.set(c.command, (m.get(c.command) ?? 0) + 1), new Map())].sort((a, b) => b[1] - a[1])),
  };
}
