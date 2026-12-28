// End-to-end check of Enhance in one paper (docs/design/plan-0.3.1.md, phases 3 and 4): Contents →
// Equations, the card of an equation, and the message after copying LaTeX.
//
//   EP_MODELS_DIR=<page models with egret-medium and latex-ocr> node e2e/enhance-paper.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The picture model is a stand-in on this computer, so nothing leaves it.

import { existsSync, mkdirSync, symlinkSync } from "node:fs";
import { join, resolve } from "node:path";

import { sleep, suite } from "./lib.mjs";
import { readsRight, standInModel } from "./lib/model.mjs";

await suite("enhance-paper", async (t) => {
  const { check, report } = t;
  const shared = process.env.EP_MODELS_DIR;
  if (!shared || !existsSync(join(shared, "latex-ocr"))) throw new Error("EP_MODELS_DIR needs the folder latex-ocr");
  process.env.EP_KEYSTORE = "memory";
  delete process.env.EP_LLM_DIR;
  const data = t.dir("enhance-paper");
  const own = `${resolve(data)}-models`;
  mkdirSync(own, { recursive: true });
  for (const m of ["latex-ocr", "egret-medium"]) if (existsSync(join(shared, m)) && !existsSync(join(own, m))) symlinkSync(join(resolve(shared), m), join(own, m), "junction");

  // What it says about an equation of the paper: the same, or a change that nothing proves.
  let changes = false;
  const model = await standInModel({ answer: readsRight((ours) => (changes ? `${ours}+q` : ours)) });
  const shown = () => model.asked.filter((a) => a.body?.messages?.some((m) => Array.isArray(m.content) && m.content.some((c) => c.type === "image_url")));
  const s = await t.launch({ args: [t.paper("arxiv-1909.13129v1.pdf")], data, webview: t.dir("enhance-paper-webview") });
  const click = (sel, text = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)}) && !x.disabled); e?.click(); return !!e; })()`);
  const says = (sel) => s.js(`document.querySelector(${JSON.stringify(sel)})?.textContent.trim() ?? null`);
  const when = (js, ms = 60000) => s.until(js, ms).catch(() => null);
  const bar = (text, ms) => when(`(() => { const e = document.querySelector(".enhance-bar"); return e?.textContent.includes(${JSON.stringify(text)}) ? e.textContent.trim() : null; })()`, ms);
  const toast = (text, ms = 60000) => when(`(() => { const e = document.querySelector(".ep-toast"); return e?.textContent.includes(${JSON.stringify(text)}) ? { text: e.textContent.trim(), button: e.querySelector("button")?.textContent.trim() ?? null } : null; })()`, ms);
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 50 ? true : null`, 30000);
    const paper = (await s.call("workspace.list_papers", {}))[0];
    const file = paper.file;
    const known = async () => (await s.call("document.known_equations", { file })).equations;
    const object = async (id) => {
      const page = (await known()).find((k) => k.object === id).page;
      return (await s.call("document.objects", { file, page })).objects.find((o) => o.id === id);
    };

    // ---- no model -------------------------------------------------------------------------------
    const panel = () => s.js(`document.querySelector('.topbar [aria-label^="Side panel"]').click()`);
    if (!(await s.js(`!!document.querySelector(".side.left")`))) await panel();
    await when(`document.querySelector('.side.left .ep-panel-tabs [aria-label="Contents"]') ? true : null`, 10000);
    await s.js(`document.querySelector('.side.left .ep-panel-tabs [aria-label="Contents"]').click()`);
    await when(`document.querySelector(".outline-switch") ? true : null`, 10000);
    await click(".outline-switch [role=radio]", "Sections");
    const head = await when(`document.querySelector(".jump-equations .jump-head") ? true : null`, 60000);
    await s.js(`document.querySelector(".jump-equations .jump-head").getAttribute("aria-expanded") === "true" || document.querySelector(".jump-equations .jump-head").click()`);
    const alone = await bar("Connect", 15000);
    await s.shot("enhance-paper-1-no-model.png");
    check("without_a_model_it_says_why_and_offers_to_connect", !!head && /Connect a model/.test(alone ?? "") && !(await s.js(`!!document.querySelector('.equation-side [aria-label^="Enhance"]')`)), { alone });

    // The equations of the paper, read by the app itself.
    const all = await known();
    for (const k of all) await s.call("document.equation", { file, object: { page: k.page, id: k.object } });
    // Short whole ones first. Not one with a tau: by it the stand-in knows a made-up equation of the trial.
    const plain = (k) => (k.latex?.includes("=") && !k.latex.includes("\\tau") && !k.doubtful ? k.latex.length : Infinity);
    const open = (await known()).filter((k) => k.check !== "sure").sort((a, b) => (plain(a) < plain(b) ? -1 : plain(a) > plain(b) ? 1 : 0));
    report.equations = { all: all.length, open: open.length, first: open[0]?.latex };
    if (open.length < 5) throw new Error("this paper has too few equations that are not proven");

    // ---- copying, without a model ------------------------------------------------------------------
    /** Copy the LaTeX from the card of an equation. */
    const card = async (id) => {
      await s.press("Escape", "Escape", 27);
      await sleep(300);
      const o = await object(id);
      const page = `document.querySelector(".pane.focused .page[data-page='${o.rect.page}']")`;
      await s.js(`(() => { const b = document.querySelector(".page-box"); b.value = "${o.rect.page}"; b.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
      await s.until(`${page} ? true : null`);
      await sleep(800);
      const w = (await s.call("document.info", { file })).sizes[o.rect.page - 1].width;
      const at = `(() => { const r = ${page}.getBoundingClientRect(); const k = r.width / ${w}; return { x: r.left + ${(o.rect.x0 + o.rect.x1) / 2} * k, y: r.top + ${(o.rect.y0 + o.rect.y1) / 2} * k }; })()`;
      const p = await s.js(at);
      await s.js(`(() => { const e = document.querySelector(".pane.focused .scroller"); e.scrollTop += ${p.y} - e.getBoundingClientRect().top - e.clientHeight / 2; })()`);
      await sleep(600);
      const q = await s.js(at);
      await s.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17, modifiers: 2 });
      await sleep(200);
      for (const type of ["mousePressed", "mouseReleased"]) await s.send("Input.dispatchMouseEvent", { type, x: q.x, y: q.y, button: "left", clickCount: 1, modifiers: 2 });
      await s.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17, modifiers: 0 });
      return when(`document.querySelector(".equation-mark") ? true : null`, 20000);
    };
    const copy = () => s.click(`document.querySelector('.ep-card [aria-label="Copy LaTeX"]')`);
    await card(open[0].object);
    await copy();
    const none = await toast("LaTeX copied", 8000);
    await s.shot("enhance-paper-2-copied.png");
    check("copying_an_unproven_one_says_so_and_offers_to_connect", /may hold a mistake/.test(none?.text ?? "") && none?.button === "Connect AI", { none });

    // ---- a model that passed its check ----------------------------------------------------------
    const server = await s.call("inference.add_server", { kind: "openai", name: "Stand-in", address: model.address });
    await s.call("inference.set_server_models", { id: server.id, models: ["stand-in"] });
    await s.call("inference.check_server_model", { id: server.id, model: "stand-in" });
    await s.call("inference.choose", { runs: "hybrid", enhance: false, routes: { equations: `${server.id}/stand-in` } });
    await s.call("document.try_equation_model", null);
    model.asked.length = 0;
    // It was set up behind the window's back; Settings reads it again.
    await s.key(",", { ctrl: true });
    await when(`document.querySelector(".settings-tab") ? true : null`, 10000);
    await s.press("Escape", "Escape", 27);
    const offered = await bar(`Enhance ${open.length}`, 20000);
    const marks = await s.js(`[...document.querySelectorAll(".equation-item")].map((e) => e.dataset.mark)`);
    check("the_button_names_the_number_and_every_picture_has_a_mark", !!offered && offered.includes(`${all.length - open.length} of ${all.length} proven`) && marks.length === all.length && marks.filter((m) => m === "compare").length === open.length, { offered, marks });

    // ---- copy, Enhance, and the clipboard ---------------------------------------------------------
    changes = true;
    const before = (await s.call("document.equation", { file, object: { page: open[0].page, id: open[0].object } })).latex;
    await card(open[0].object);
    await copy();
    const offer = await toast("not proven", 8000);
    check("with_a_model_the_message_offers_enhance", offer?.text.startsWith("LaTeX copied, but it is not proven.") && offer.button === "Enhance", { offer });
    // From here on nothing may be written to the clipboard: it may hold something else by now.
    await s.js(`(() => { window.__writes = 0; for (const how of ["write", "writeText"]) { const real = navigator.clipboard[how].bind(navigator.clipboard); navigator.clipboard[how] = (x) => (window.__writes++, real(x)); } })()`);
    if (offer?.button !== "Enhance") throw new Error("the message does not offer Enhance");
    await s.click(`document.querySelector(".ep-toast button")`);
    const consent = await when(`document.querySelector(".equation-check p")?.textContent ?? null`, 10000);
    await sleep(1500);
    check("the_first_picture_of_a_paper_needs_a_yes", /picture of this equation/.test(consent ?? "") && shown().length === 0, { consent, sent: shown().length });
    await click(".equation-check button", "Check");
    const ended = await when(`(() => { const e = document.querySelector(".ep-toast"); return /changed the LaTeX|found nothing/.test(e?.textContent ?? "") ? { text: e.textContent.trim(), button: e.querySelector("button")?.textContent.trim() ?? null } : null; })()`, 120000);
    await sleep(500);
    await s.shot("enhance-paper-3-looked.png");
    const writes = await s.js(`window.__writes`);
    const after = await s.call("document.equation", { file, object: { page: open[0].page, id: open[0].object } });
    report.changed = { before, after: after.latex, other: after.other ?? null, ended };
    check("the_clipboard_stays_as_it_was", writes === 0, { writes });
    check("nothing_unproven_is_called_better", !!ended && after.check !== "sure" && !/better/.test(ended.text), { ended });
    check("a_changed_reading_keeps_the_first_one", after.corrected === true && after.other === before, { other: after.other });
    const two = await when(`(() => { const e = [...document.querySelectorAll(".pick-reading .reading")]; return e.length === 2 && e.every((x) => x.querySelector(".katex, pre.latex")) ? e.map((x) => x.textContent) : null; })()`, 10000);
    await s.shot("enhance-paper-4-before-after.png");
    await click(".pick-reading .reading button", "Use this");
    const picked = await when(`document.querySelector('.reading[data-used="true"]')?.textContent ?? null`, 10000);
    const chosen = await s.call("document.equation", { file, object: { page: open[0].page, id: open[0].object } });
    check("before_and_after_are_shown_and_the_person_picks", two?.length === 2 && /Before/.test(picked ?? "") && chosen.latex === before && chosen.picked === true && chosen.check !== "sure", { two: two?.length, picked, latex: chosen.latex === before });
    changes = false;
    await s.press("Escape", "Escape", 27);

    // ---- one, all, stop, start again --------------------------------------------------------------
    const sent = () => new Set(shown().map((a) => a.body.messages.flatMap((m) => m.content).find((c) => c.type === "image_url").image_url.url)).size;
    await s.js(`[...document.querySelectorAll('.equation-item[data-mark="compare"] .equation-side [aria-label^="Enhance"]')][0].click()`);
    const one = await when(`document.querySelectorAll('.equation-side [aria-label^="Enhance"]').length === ${open.length - 2} ? true : null`, 120000);
    const looked = async () => (await known()).filter((k) => k.looked_by).length;
    check("one_is_enhanced_by_its_own_button", one === true && (await looked()) === 2, { looked: await looked() });
    model.waits = 700;
    await click(".enhance-bar button", "Enhance");
    const runs = await bar("Enhancing: 1 of", 120000);
    await s.shot("enhance-paper-5-running.png");
    await click(".enhance-bar button", "Stop");
    const rest = await when(`(() => { const e = document.querySelector(".enhance-bar"); return e && !e.querySelector(".enhance-run") ? e.textContent.trim() : null; })()`, 30000);
    const kept = await looked();
    await sleep(3000);
    check("stop_ends_it_and_keeps_what_is_done", !!runs && !!rest && kept >= 3 && (await looked()) === kept && !saysFault(rest), { runs, rest, kept });
    model.waits = 0;
    // Closing the panel does not lose the work.
    await click(".enhance-bar button", "Enhance");
    await bar("Enhancing", 10000);
    await panel();
    let end = 0;
    for (const until = Date.now() + 300000; Date.now() < until && end < open.length; await sleep(1000)) end = await looked();
    check("start_again_goes_on_with_the_rest_with_the_panel_closed", end === open.length, { end, of: open.length, pictures: sent() });
    await panel();
    await when(`document.querySelector(".enhance-bar") ? true : null`, 10000);

    // ---- narrow ---------------------------------------------------------------------------------
    const narrow = await s.js(`(() => { const p = document.querySelector(".side-panel"); p.style.width = "200px"; p.style.maxWidth = "200px"; const w = p.getBoundingClientRect().right; return [...p.querySelectorAll(".enhance-bar *, .equation-side *")].filter((e) => e.getBoundingClientRect().right > w + 1).map((e) => e.className || e.tagName); })()`);
    await s.shot("enhance-paper-6-narrow.png");
    check("a_narrow_panel_cuts_nothing_off", narrow.length === 0, { narrow });

    // ---- looked at already, and a message without a button -----------------------------------------
    await card(open[1].object);
    await copy();
    const done = await toast("checked it", 8000);
    check("one_a_model_has_seen_offers_nothing_more", /stand-in checked it, but it is not proven/.test(done?.text ?? "") && done.button === null, { done });
  } finally {
    await s.shot("enhance-paper-last.png");
    await s.close();
    model.close();
  }
});

/** The bar says that something failed. */
function saysFault(text) {
  return /could not|failed/i.test(text ?? "");
}
