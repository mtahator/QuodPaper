// End-to-end check of connections (Stage E, design connections-2026-12-16 §16.9): two papers that
// share an equation (Laplace's, and steady heat conduction), no language model and no network.
//
//   node e2e/connections.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Find connections reads the library on this computer; the Connected panel then lists the other
// paper with its kind and the quotes on both sides; a quote of this paper goes to its page; the
// map draws both papers; the paper's methods are listed; Settings has the Knowledge packs page.
// Shots in Light and Dark.

import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

import { launch as launchApp, sleep } from "./lib.mjs";

const [exe, scratch, out] = process.argv.slice(2);
const root = resolve(import.meta.dirname, "..");
const bem = join(root, ".fixtures/papers/arxiv-2401.11616v1.pdf");
const heat = join(root, ".fixtures/papers/arxiv-2609.35538v1.pdf");
const report = {};
const failures = [];
const check = (name, ok, detail) => {
  report[name] = { ok, ...detail };
  if (!ok) failures.push(name);
};
mkdirSync(out, { recursive: true });

delete process.env.EP_LLM_DIR;
const data = join(scratch, "connections");
const webview = join(scratch, "connections-webview");
rmSync(data, { recursive: true, force: true });
rmSync(webview, { recursive: true, force: true });
const s = await launchApp({ exe, args: [bem, heat], data, webview, port: 9399, out, consoleLog: [] });
const click = (sel, text) =>
  s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => ${text ? `x.textContent.includes(${JSON.stringify(text)})` : "true"}); e?.click(); return !!e; })()`);
const theme = async (label) => {
  await click('.topbar [aria-label^="Theme"]');
  await sleep(200);
  await click(".ep-menu [role='menuitemradio'], .ep-menu button", label);
  await sleep(300);
};

try {
  await s.until(`document.querySelector(".pane.focused img.page-canvas")`, 30000);
  await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
  await s.until(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]') ? true : null`, 4000);
  await click('.side.left [role="tab"][aria-label^="Connected"]');
  const empty = await s.until(`document.querySelector(".connected") ? document.querySelector(".connected").textContent : null`, 10000);
  check("panel_opens_before_anything_is_read", /Find connections|Nothing in the library/.test(empty ?? ""), { empty: empty?.slice(0, 120) });

  // Find connections: both papers profiled on this computer, then the edge appears.
  await click(".connected-actions button", "Find connections");
  const row = await s.until(`document.querySelector(".connected-list .connected-kind")?.textContent ?? null`, 180000);
  await s.shot("connections-panel.png");
  check("the_other_paper_is_listed_with_its_kind", /Same equation|Method applied/.test(row ?? ""), { row });

  await click(".connected-list .connected-row");
  const quotes = await s.until(`(() => { const q = document.querySelectorAll(".connected-quotes blockquote"); return q.length >= 2 ? [...q].map((x) => x.textContent.slice(0, 80)) : null; })()`, 5000);
  check("quotes_on_both_sides", (quotes?.length ?? 0) >= 2 && quotes.some((q) => /Laplace|heat/i.test(q)), { quotes });
  const before = await s.js(`document.querySelector(".pane.focused .scroller")?.scrollTop ?? 0`);
  await click(".connected-quotes .connected-quote");
  await sleep(600);
  const after = await s.js(`document.querySelector(".pane.focused .scroller")?.scrollTop ?? 0`);
  check("a_quote_goes_to_its_page", after !== before, { before, after });

  const methods = await s.js(`document.querySelectorAll(".connected-list")[1]?.querySelectorAll(".connected-item").length ?? 0`);
  check("methods_in_this_paper", methods > 0, { methods });

  await click(".connected-actions button", "Map");
  const dots = await s.until(`document.querySelectorAll(".ep-dialog .connections-map .map-paper").length || null`, 10000);
  await s.shot("connections-map-light.png");
  check("map_draws_both_papers", dots === 2, { dots });
  await s.key("Escape");

  await theme("Dark");
  await s.shot("connections-panel-dark.png");
  await click(".connected-actions button", "Map");
  await s.until(`document.querySelector(".ep-dialog .connections-map") ? true : null`, 10000);
  await s.shot("connections-map-dark.png");
  await s.key("Escape");
  await theme("Light");

  await s.key(",", { ctrl: true });
  await s.until(`document.querySelector(".ep-dialog .settings") ? true : null`, 5000);
  await click('.settings-tab[data-page="packs"]');
  const packs = await s.until(`document.querySelector(".settings-page:not([hidden])")?.textContent ?? null`, 5000);
  await s.shot("connections-settings-packs.png");
  check("settings_has_knowledge_packs", /Knowledge packs/.test(packs ?? "") && /Add pack from folder/.test(packs ?? ""), {});
  await s.key("Escape");
} finally {
  s.app.kill();
}

writeFileSync(join(out, "connections.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
console.log(failures.length === 0 ? "PASS" : `FAIL: ${failures.join(", ")}`);
process.exit(failures.length === 0 ? 0 : 1);
