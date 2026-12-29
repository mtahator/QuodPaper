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
  // To "are the two the same?": yes only where the test says so.
  let agrees = false;
  const reads = readsRight((ours) => (changes ? `${ours}+q` : ours));
  const model = await standInModel({ answer: (a) => (a.system.startsWith("You compare two pictures") ? JSON.stringify({ differences: agrees ? [] : ["A has x, B has y"], same: agrees }) : reads(a)) });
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
    check("without_a_model_it_says_why_and_offers_to_connect", !!head && /A language model can read difficult equations more accurately/.test(alone ?? "") && /Connect AI/.test(alone ?? "") && !(await s.js(`!!document.querySelector('.equation-side [aria-label^="Enhance"]')`)), { alone });

    // The equations of the paper, read by the app itself.
    const all = await known();
    for (const k of all) await s.call("document.equation", { file, object: { page: k.page, id: k.object } });
    // Short whole ones first. Not one with a tau: by it the stand-in knows a made-up equation of the trial.
    const plain = (k) => (k.latex?.includes("=") && !k.latex.includes("\\tau") && !k.doubtful ? k.latex.length : Infinity);
    const open = (await known()).filter((k) => k.check !== "sure").sort((a, b) => (plain(a) < plain(b) ? -1 : plain(a) > plain(b) ? 1 : 0));
    report.equations = { all: all.length, open: open.length, first: open[0]?.latex };
    if (open.length < 5) throw new Error("this paper has too few equations that are not proven");

    // The list is drawn anew once, when the paper is prepared.
    await when(`document.querySelectorAll('.equation-item[data-mark="compare"]').length === ${open.length} ? true : null`, 60000);
    for (let was = null, same = 0; same < 6; await sleep(500)) {
      const first = await s.js(`(() => { const e = document.querySelector(".equation-item"); const old = !!e?.dataset.seen; if (e) e.dataset.seen = "1"; return old; })()`);
      same = first && was !== null ? same + 1 : 0;
      was = first;
    }

    // ---- Compare: the page and the reading together ---------------------------------------------------
    const item = (id) => `document.querySelectorAll(".equation-item")[${all.findIndex((k) => k.object === id)}]`;
    /** The bottom row of the card: one line, nothing cut off, the tick first of the small icons. */
    const row = `() => { const f = document.querySelector(".peek .ep-card-foot"); if (!f) return null; const box = f.getBoundingClientRect(); const all = [...f.querySelectorAll("button")].map((b) => b.getBoundingClientRect()); const small = [...f.querySelectorAll(".ep-icon-button")]; return { icons: small.length, first: small[0]?.classList.contains("confirm-tick") ?? false, fits: f.scrollWidth <= f.clientWidth && all.every((r) => r.left >= box.left && r.right <= box.right + 0.5 && Math.abs((r.top + r.bottom) / 2 - (all[0].top + all[0].bottom) / 2) < 2), same: new Set(small.map((b) => b.offsetWidth)).size === 1 }; }`;
    /** Press Compare in the list; what is on screen once the card is there. */
    const compare = async (id, how = "click") => {
      const button = `${item(id)}.querySelector(".equation-open")`;
      // The pictures of the list are drawn as they come into view and move what is below them.
      for (let was = null, still = 0, i = 0; still < 3 && i < 40; i++) {
        const top = await s.js(`(${button}.scrollIntoView({ block: "center" }), ${button}.getBoundingClientRect().top)`);
        still = top === was ? still + 1 : 0;
        was = top;
        await sleep(200);
      }
      if (how === "click") await s.click(button);
      else {
        await s.js(`${button}.focus()`);
        await s.press("Enter", "Enter", 13, 0, "\r");
      }
      const marked = await when(`document.querySelector(".pane.focused .flash-box") ? true : null`, 8000);
      const o = await object(id);
      const w = (await s.call("document.info", { file })).sizes[o.rect.page - 1].width;
      await when(`(() => { const c = document.querySelector(".peek .ep-card"); const i = c?.querySelector('.compared img'); return i?.naturalWidth && c.querySelector('[data-side="read"] :is(math, pre.latex)') ? true : null; })()`, 20000);
      await sleep(400);
      return s.js(`(() => {
        const page = document.querySelector(".pane.focused .page[data-page='${o.rect.page}']")?.getBoundingClientRect();
        const view = document.querySelector(".pane.focused .scroller").getBoundingClientRect();
        const card = document.querySelector(".peek")?.getBoundingClientRect();
        if (!page || !card) return null;
        const k = page.width / ${w};
        const e = { left: page.left + ${o.rect.x0} * k, right: page.left + ${o.rect.x1} * k, top: page.top + ${o.rect.y0} * k, bottom: page.top + ${o.rect.y1} * k };
        const read = document.querySelector('.peek [data-side="read"]');
        return {
          marked: ${marked === true},
          seen: e.top >= view.top && e.bottom <= view.bottom,
          free: card.bottom <= e.top || card.top >= e.bottom || card.right <= e.left || card.left >= e.right,
          inside: card.top >= 0 && card.bottom <= innerHeight && card.left >= 0 && card.right <= innerWidth,
          both: [...document.querySelectorAll(".peek .compared figcaption")].map((x) => x.textContent),
          drawn: !!read?.querySelector("math"),
          katex: !!document.querySelector(".peek .katex"),
          line: document.querySelector(".peek .compare-line")?.textContent.trim() ?? null,
          latex: document.querySelector(".peek pre.latex")?.textContent.trim() ?? null,
          copy: !!document.querySelector('.peek [aria-label="Copy LaTeX"]'),
          focus: !!document.activeElement?.closest(".peek"),
          row: (${row})(),
          state: document.querySelector(".peek .equation-mark")?.textContent.trim() ?? null,
        };
      })()`);
    };
    const good = (c) => !!c && c.marked && c.seen && c.free && c.inside && c.both.join("|") === "On the page|As read" && !!c.latex && c.copy && !c.katex && c.row?.fits && c.row.first && c.row.same;
    const named = await s.js(`${item(open[0].object)}.querySelector(".equation-open").getAttribute("aria-label")`);
    const clicked = await compare(open[0].object);
    await s.shot("enhance-paper-compare-light.png");
    check("compare_goes_to_the_equation_and_shows_both", good(clicked) && clicked.drawn && /^Compare equation .*with the page$/.test(named ?? "") && /^Are both the same\? If yes, press the tick below\. If not, /.test(clicked.line ?? ""), { named, clicked });
    await s.press("Escape", "Escape", 27);
    await sleep(300);
    const keys = await compare(open.at(-1).object, "keys");
    await s.shot("enhance-paper-compare-keys.png");
    await s.press("Escape", "Escape", 27);
    await sleep(300);
    const back = await s.js(`document.activeElement?.classList.contains("equation-open") ?? false`);
    check("compare_works_with_the_keyboard_and_gives_the_focus_back", good(keys) && keys.focus && back, { keys, back });
    // ---- the reader's own tick -----------------------------------------------------------------------
    const tick = `document.querySelector(".peek .confirm-tick")`;
    const ticked = () => s.js(`(() => { const b = ${tick}; const m = document.querySelector(".peek .equation-mark"); return { on: b.getAttribute("aria-pressed"), name: b.getAttribute("aria-label"), dim: +getComputedStyle(b).opacity < 1, line: m?.textContent.trim() ?? null, mark: m?.querySelector("[data-mark]")?.dataset.mark ?? null, asks: !!document.querySelector(".peek .compare-line"), list: ${item(open[0].object)}.dataset.mark }; })()`);
    const until = (mark) => when(`${item(open[0].object)}.dataset.mark === "${mark}" ? true : null`, 10000);
    const word = async () => { const k = (await known()).find((x) => x.object === open[0].object); return [!!k.confirmed, k.check]; };
    await compare(open[0].object);
    const pale = await ticked();
    await s.click(tick);
    await until("confirmed");
    const set = await ticked();
    const setIs = await word();
    await s.shot("enhance-paper-confirmed.png");
    await s.js(`${tick}.focus()`);
    await s.press(" ", "Space", 32, 0, " ");
    await until("compare");
    const bare = await ticked();
    const offIs = await word();
    await s.click(tick);
    await until("confirmed");
    check("the_reader_confirms_with_a_tick_and_takes_it_off",
      pale.on === "false" && pale.dim && /^Confirm: same as on the page$/.test(pale.name) && /Not proven/.test(pale.line) && pale.asks &&
      set.on === "true" && !set.dim && /Press to take it off/.test(set.name) && /^Confirmed by you/.test(set.line) && set.mark === "confirmed" && !set.asks && `${setIs}` === "true,compare" &&
      bare.on === "false" && /Not proven/.test(bare.line) && bare.asks && `${offIs}` === "false,compare", { pale, set, setIs, bare, offIs });
    await s.press("Escape", "Escape", 27);
    await sleep(300);
    // Beside "Not proven" stands why, in plain words.
    const whys = {};
    for (const k of open) { const e = await s.call("document.equation", { file, object: { page: k.page, id: k.object } }); whys[e.why ?? "none"] = (whys[e.why ?? "none"] ?? 0) + 1; }
    check("each_one_that_is_not_proven_says_why", !whys.none && /^Not proven: [a-z ,]+$/.test(pale.line), { whys, line: pale.line });
    // A proven one under the reader's tick: green, and blue again without it.
    const proven = all[(await known()).findIndex((k) => k.check === "sure")];
    const both = [];
    const colours = {};
    if (proven) {
      const confirm = async (latex) => s.call("document.confirm_equation", { file, object: { page: proven.page, id: proven.object }, latex });
      const latex = (await known()).find((k) => k.object === proven.object).latex;
      both.push(await confirm(latex), await confirm(null));
      const ofList = `(() => { const c = (m) => { const e = document.querySelector('.equation-side [data-mark="' + m + '"]'); return e ? { colour: getComputedStyle(e).color, name: e.getAttribute("aria-label") } : null; }; const probe = document.createElement("i"); document.body.append(probe); const v = (t) => { probe.style.color = "var(--" + t + ")"; return getComputedStyle(probe).color; }; const r = { confirmed: c("confirmed"), sure: c("sure"), success: v("success"), proven: v("proven") }; probe.remove(); return r; })()`;
      for (const theme of ["Dark", "Night", "Sepia", "High contrast", "Light"]) {
        if (!(await s.theme(theme))) throw new Error(`no theme ${theme}`);
        await sleep(500);
        colours[theme] = await s.js(ofList);
        await s.shot(`enhance-paper-ticks-${theme.toLowerCase().replace(" ", "-")}.png`);
      }
    }
    check("the_proof_is_there_again_when_the_tick_is_taken_off", both.length === 2 && both[0].confirmed === true && !both[1].confirmed && both.every((e) => e.check === "sure"), { both: both.map((e) => [e.confirmed, e.check]) });
    check("the_two_ticks_differ_in_every_theme", Object.keys(colours).length === 5 && Object.values(colours).every((c) => c.confirmed && c.sure && c.confirmed.colour === c.success && c.sure.colour === c.proven && c.success !== c.proven && /^Confirmed by you/.test(c.confirmed.name) && /proven by the app/.test(c.sure.name)), { colours });
    await compare(open[0].object);
    await s.click(`document.querySelector('.peek [aria-label="Copy LaTeX"]')`);
    const quiet = await when(`document.querySelector(".ep-toast")?.textContent.trim() ?? null`, 8000);
    check("a_confirmed_one_is_copied_without_a_warning", /LaTeX copied/.test(quiet ?? "") && !/proven|mistake/.test(quiet), { quiet });
    await s.click(tick);
    await until("compare");
    await s.press("Escape", "Escape", 27);
    await when(`document.querySelector(".ep-toast") ? null : true`, 15000);

    const plainMarks = await s.js(`[...document.querySelectorAll(".equation-item")].filter((e) => (e.dataset.mark === "sure") === !!e.querySelector(".equation-open")).length`);
    check("only_what_can_be_pressed_is_a_button", plainMarks === 0, { plainMarks });
    const signs = await s.js(`[...document.querySelectorAll(".equation-item")].map((e) => { const m = e.querySelector("[data-mark]"); const n = e.querySelector(".equation-number").getBoundingClientRect(); const b = m.getBoundingClientRect(); return { mark: e.dataset.mark, name: m.getAttribute("aria-label"), tip: !!m.dataset.tip, words: m.textContent.trim(), beside: b.left >= n.right - 1 && b.top < n.bottom && b.bottom > n.top }; })`);
    check("each_number_has_a_small_mark_beside_it_and_no_words", signs.length === all.length && signs.every((m) => m.name && m.tip && !m.words && m.beside), { signs: signs.filter((m) => !(m.name && m.tip && !m.words && m.beside)).slice(0, 3) });

    // ---- the menu, in the list and on the page ------------------------------------------------------
    const entries = () => when(`(() => { const e = [...document.querySelectorAll('[role="menuitem"]')].map((x) => x.textContent.trim()); return e.length ? e : null; })()`, 5000);
    const right = async (at) => {
      for (const type of ["mousePressed", "mouseReleased"]) await s.send("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: "right", clickCount: 1 });
      return entries();
    };
    const middle = (js) => s.js(`(() => { const r = ${js}.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    await s.js(`${item(open[0].object)}.scrollIntoView({ block: "center" })`);
    await sleep(300);
    const inList = await right(await middle(`${item(open[0].object)}.querySelector(".outline-title")`));
    await s.shot("enhance-paper-menu-list.png");
    await s.press("Escape", "Escape", 27);
    await sleep(200);
    // The menu key: the same menu, with no place of the mouse.
    await s.js(`(() => { const e = ${item(open[0].object)}.querySelector(".outline-title"); e.focus(); e.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 0, clientY: 0 })); })()`);
    const byKey = await entries();
    await s.press("Escape", "Escape", 27);
    await sleep(200);
    await compare(open[0].object);
    await s.press("Escape", "Escape", 27);
    await sleep(300);
    const o0 = await object(open[0].object);
    const w0 = (await s.call("document.info", { file })).sizes[o0.rect.page - 1].width;
    const onPage = await right(await s.js(`(() => { const r = document.querySelector(".pane.focused .page[data-page='${o0.rect.page}']").getBoundingClientRect(); const k = r.width / ${w0}; return { x: r.left + ${(o0.rect.x0 + o0.rect.x1) / 2} * k, y: r.top + ${(o0.rect.y0 + o0.rect.y1) / 2} * k }; })()`));
    await s.shot("enhance-paper-menu-page.png");
    const three = ["Compare with the page", "Edit LaTeX", "Copy LaTeX"];
    check("the_menu_is_the_same_in_the_list_and_on_the_page", [inList, byKey, onPage].every((m) => m && three.every((x) => m.includes(x)) && !m.includes("Enhance")), { inList, byKey, onPage });

    // ---- LaTeX by hand --------------------------------------------------------------------------------
    await s.js(`[...document.querySelectorAll('[role="menuitem"]')].find((e) => e.textContent.includes("Edit LaTeX")).click()`);
    const typed = async (text) => {
      await when(`document.querySelector(".edit-latex textarea") ? true : null`, 20000);
      await s.js(`(() => { const e = document.querySelector(".edit-latex textarea"); e.value = ${JSON.stringify(text)}; e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
      await sleep(900);
    };
    const button = (name) => s.js(`(() => { const e = [...document.querySelectorAll(".peek .ep-card button")].find((x) => x.textContent.trim() === ${JSON.stringify(name)} && !x.disabled); e?.click(); return !!e; })()`);
    const saved = () => when(`!document.querySelector(".edit-latex") && document.querySelector(".peek .equation-mark") ? document.querySelector(".peek .equation-mark").textContent.trim() : null`, 60000);
    const now = () => s.call("document.equation", { file, object: { page: open[0].page, id: open[0].object } });
    const app = (await now()).latex;
    const mine = "a_{n}+\\frac{b}{c}=0";
    await typed(mine);
    const typing = await s.js(`({ drawn: !!document.querySelector(".edit-latex math mfrac"), picture: !!document.querySelector(".peek .compared img")?.naturalWidth, buttons: [...document.querySelectorAll(".edit-latex button")].map((e) => e.textContent.trim()) })`);
    await s.shot("enhance-paper-edit-typing.png");
    // A press beside the card does not lose what was typed.
    await s.js(`document.querySelector(".topbar").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }))`);
    const stays = await s.js(`!!document.querySelector(".edit-latex textarea")`);
    await button("Save");
    const keptMark = await saved();
    await s.shot("enhance-paper-edit-saved.png");
    const byHand = await now();
    const penned = await when(`${item(open[0].object)}.dataset.mark === "edited" ? true : null`, 10000);
    check("latex_is_corrected_by_hand_and_drawn_while_typing", typing.drawn && typing.picture && typing.buttons.join("|") === "Save|Cancel" && stays && /Edited by you/.test(keptMark ?? "") && byHand.edited === true && byHand.latex === mine && byHand.check !== "sure" && penned === true, { typing, stays, keptMark, byHand, penned });
    await button("Edit LaTeX");
    await typed("\\nothing{");
    const undrawn = await s.js(`document.querySelector(".edit-latex .not-drawn")?.textContent ?? null`);
    await button("Save");
    await saved();
    const odd = await now();
    check("latex_that_cannot_be_drawn_is_said_and_kept", /cannot be drawn here/.test(undrawn ?? "") && odd.latex === "\\nothing{" && odd.check !== "sure", { undrawn, odd });
    await button("Edit LaTeX");
    await when(`document.querySelector(".edit-latex textarea") ? true : null`, 10000);
    await button("Back to the app's reading");
    await saved();
    const again = await now();
    check("the_reading_of_the_app_comes_back", again.latex === app && !again.edited, { app, again });
    await s.press("Escape", "Escape", 27);
    await sleep(300);

    const looks = {};
    // The first pixel of the picture in the card: the paper of the page, in its colour.
    const ground = () => s.js(`(async () => { const b = await createImageBitmap(await (await fetch(document.querySelector(".peek .compared img").src)).blob()); const c = new OffscreenCanvas(1, 1).getContext("2d"); c.drawImage(b, 0, 0); return c.getImageData(0, 0, 1, 1).data[0]; })()`);
    const grounds = {};
    for (const theme of ["Dark", "Light"]) {
      // The button of the themes is folded away in a narrow window.
      await s.send("Emulation.clearDeviceMetricsOverride", {});
      await sleep(400);
      if (!(await s.theme(theme))) throw new Error(`no theme ${theme}`);
      for (const w of [1400, 760]) {
        await s.send("Emulation.setDeviceMetricsOverride", { width: w, height: 700, deviceScaleFactor: 1, mobile: false });
        await sleep(600);
        looks[`${theme}-${w}`] = await compare(open[1].object);
        await s.shot(`enhance-paper-compare-${theme.toLowerCase()}-${w}.png`);
        await button("Edit LaTeX");
        await typed(mine);
        grounds[`${theme}-${w}`] = await ground();
        await s.shot(`enhance-paper-edit-${theme.toLowerCase()}-${w}.png`);
        await button("Cancel");
        await s.press("Escape", "Escape", 27);
        await sleep(300);
      }
    }
    await s.send("Emulation.clearDeviceMetricsOverride", {});
    await sleep(500);
    check("compare_fits_a_narrow_window_and_both_themes", Object.values(looks).every(good), { looks });
    check("the_picture_in_the_card_has_the_colour_of_the_page", Object.entries(grounds).every(([k, v]) => (k.startsWith("Dark") ? v < 90 : v > 200)), { grounds });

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
    // It was set up behind the window's back; Settings reads it again.
    const readAgain = async () => {
      await s.key(",", { ctrl: true });
      await when(`document.querySelector('.settings-tab[data-page="llm"]') ? true : null`, 10000);
      await click('.settings-tab[data-page="llm"]');
      await sleep(2000);
      await s.press("Escape", "Escape", 27);
      const gone = await when(`document.querySelector(".settings-tab") ? null : true`, 3000);
      // Then the card that was under them.
      await s.press("Escape", "Escape", 27);
      await sleep(300);
      if (!gone) throw new Error(`Settings stayed open: ${await s.js(`document.activeElement?.outerHTML.slice(0, 200)`)}`);
    };
    const to = `${server.id}/stand-in`;
    // As 0.3.0 leaves it: every kind of work it knew goes to the service, and no word of equations.
    const older = Object.fromEntries(["chat", "reading", "explain", "digest", "links", "notes", "sorting", "translate"].map((k) => [k, to]));
    model.asked.length = 0;
    await s.call("inference.choose", { runs: "local", enhance: false, routes: { ...older, equations: "off" } });
    await readAgain();
    const off = await bar("not sent to a model", 20000);
    const offButton = await s.js(`!!document.querySelector(".enhance-bar .ep-button") || !!document.querySelector(".equation-enhance")`);
    check("switched_off_stays_off_with_one_quiet_line", !!off && !offButton && !/Connect AI/.test(off), { off, offButton });
    await s.call("inference.choose", { routes: older });
    await readAgain();
    const older1 = await bar(`Enhance all (${open.length})`, 20000);
    await s.shot("enhance-paper-offered.png");
    await click(".enhance-bar button", "Enhance");
    const asks = await when(`document.querySelector(".enhance-ask")?.textContent.trim() ?? null`, 20000);
    await sleep(1000);
    const before0 = shown().length;
    await s.shot("enhance-paper-offered-asks.png");
    await click(".enhance-ask button", "Not now");
    await sleep(500);
    const kept0 = (await s.call("inference.models", null)).routes?.equations ?? null;
    check("a_service_of_an_older_version_is_offered_and_nothing_is_sent_before_the_yes", !!older1 && !/Connect AI/.test(older1) && /stand-in is then kept for equations/.test(asks ?? "") && before0 === 0 && kept0 === null, { older1, asks, before0, kept0 });
    await s.call("inference.choose", { runs: "hybrid", routes: { equations: to } });
    // One that makes mistakes: the button is there with a warning, and works on a press only.
    const well = model.answer;
    const tryWeak = async () => {
      model.answer = ({ system }) => (system.startsWith("You copy") ? "```latex\nx+y\n```" : "SAME");
      const tried = await s.call("document.try_equation_model", null);
      model.answer = well;
      await readAgain();
      return tried;
    };
    const weak = await tryWeak();
    model.asked.length = 0;
    const warned = await bar(`Enhance all (${open.length})`, 20000);
    await s.shot("enhance-paper-weak-model.png");
    await click(".enhance-bar button", "Enhance all");
    const weakAsks = await when(`document.querySelector(".enhance-ask")?.textContent.trim() ?? null`, 20000);
    await sleep(1000);
    const weakSent = shown().length;
    await click(".enhance-ask button", "Not now");
    await when(`document.querySelector(".enhance-ask") ? null : true`, 10000);
    check("a_weaker_model_works_on_a_press_with_a_warning", weak.fit === "mistakes" && /made mistakes in the check, so look at the results/.test(warned ?? "") && /Choose another/.test(warned ?? "") && new RegExp(`stand-in .*pictures of ${open.length} equations`).test(weakAsks ?? "") && weakSent === 0, { fit: weak.fit, warned, weakAsks, weakSent });
    await s.call("document.try_equation_model", null);
    model.asked.length = 0;
    await readAgain();
    const offered = await bar(`Enhance all (${open.length})`, 20000);
    const marks = await s.js(`[...document.querySelectorAll(".equation-item")].map((e) => e.dataset.mark)`);
    check("the_button_names_the_number_and_every_picture_has_a_mark", !!offered && offered.includes(`${all.length - open.length} of ${all.length} proven`) && marks.length === all.length && marks.filter((m) => m === "compare").length === open.length, { offered, marks });

    // ---- copy, Enhance, and the clipboard ---------------------------------------------------------
    changes = true;
    const before = (await s.call("document.equation", { file, object: { page: open[0].page, id: open[0].object } })).latex;
    await card(open[0].object);
    const full = await s.js(`(${row})()`);
    check("the_row_of_the_card_holds_every_icon", full?.fits && full.first && full.same, { full });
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
    const two = await when(`(() => { const e = [...document.querySelectorAll(".pick-reading .reading")]; return e.length === 2 && e.every((x) => x.querySelector("math, pre.latex")) ? e.map((x) => x.textContent) : null; })()`, 10000);
    await s.shot("enhance-paper-4-before-after.png");
    await click(".pick-reading .reading button", "Use this");
    const picked = await when(`[...document.querySelectorAll('.reading[data-used="true"]')].find((e) => e.textContent.includes("Before"))?.textContent ?? null`, 10000);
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
    // The rest by a model that made mistakes: a press is enough. Closing the panel does not lose the work.
    const nowWeak = (await tryWeak()).fit;
    check("no_mark_where_the_comparison_finds_a_difference", !(await known()).some((k) => k.likely));
    agrees = true;
    await bar("made mistakes", 20000);
    await click(".enhance-bar button", "Enhance");
    await bar("Enhancing", 10000);
    await panel();
    let end = 0;
    for (const until = Date.now() + 300000; Date.now() < until && end < open.length; await sleep(1000)) end = await looked();
    check("start_again_goes_on_with_the_rest_with_the_panel_closed", nowWeak === "mistakes" && end === open.length, { nowWeak, end, of: open.length, pictures: sent() });
    await panel();
    await when(`document.querySelector(".enhance-bar") ? true : null`, 10000);

    // ---- Likely right: a model looked twice, and the characters of the PDF agree ----------------------
    const likely = (await known()).filter((k) => k.likely);
    if (likely.length > 0) {
      const id = likely[0].object;
      const count = await bar(`${likely.length} likely right`, 10000);
      const at = `(() => { const e = document.querySelector('.equation-side [data-mark="likely"]'); const probe = document.createElement("i"); document.body.append(probe); const v = (t) => { probe.style.color = "var(--" + t + ")"; return getComputedStyle(probe).color; }; const r = { colour: getComputedStyle(e).color, likely: v("likely"), proven: v("proven"), success: v("success"), name: e.getAttribute("aria-label"), ring: !!e.querySelector("circle"), others: [...document.querySelectorAll('.equation-side [data-mark="sure"]')].every((x) => x.querySelector("circle")) }; probe.remove(); return r; })()`;
      const looks = {};
      for (const theme of ["Dark", "Night", "Sepia", "High contrast", "Light"]) {
        if (!(await s.theme(theme))) throw new Error(`no theme ${theme}`);
        await s.js(`${item(id)}.scrollIntoView({ block: "center" })`);
        await sleep(500);
        looks[theme] = await s.js(at);
        await s.shot(`enhance-paper-likely-${theme.toLowerCase().replace(" ", "-")}.png`);
      }
      check("likely_right_has_a_mark_of_its_own_in_every_theme", !!count && Object.values(looks).every((c) => c.colour === c.likely && new Set([c.likely, c.proven, c.success]).size === 3 && !c.ring && c.others && /^Likely right: a model and the characters of the PDF agree/.test(c.name)), { count, looks });
      const seen = await compare(id);
      await s.shot("enhance-paper-likely-card.png");
      const line = await ticked();
      await s.click(`document.querySelector('.peek [aria-label="Copy LaTeX"]')`);
      const said = await when(`document.querySelector(".ep-toast")?.textContent.trim() ?? null`, 8000);
      const mark = () => s.js(`${item(id)}.dataset.mark`);
      await s.click(tick);
      await when(`${item(id)}.dataset.mark === "confirmed" ? true : null`, 10000);
      const over = [await mark(), (await ticked()).line];
      await s.click(tick);
      await when(`${item(id)}.dataset.mark === "likely" ? true : null`, 10000);
      check("it_is_no_proof_and_no_warning_and_the_tick_goes_over_it", good(seen) && /^Likely right/.test(line.line ?? "") && line.mark === "likely" && /LaTeX copied/.test(said ?? "") && !/proven|mistake/.test(said) && over[0] === "confirmed" && /^Confirmed by you/.test(over[1]) && (await mark()) === "likely" && likely.every((k) => k.check !== "sure"), { line, said, over });
      await s.press("Escape", "Escape", 27);
    }
    check("some_are_likely_right", likely.length > 0, { likely: likely.length, of: open.length });

    // ---- narrow ---------------------------------------------------------------------------------
    const narrow = await s.js(`(() => { const p = document.querySelector(".side-panel"); p.style.width = "200px"; p.style.maxWidth = "200px"; const w = p.getBoundingClientRect().right; return [...p.querySelectorAll(".enhance-bar *, .equation-side *")].filter((e) => e.getBoundingClientRect().right > w + 1).map((e) => e.className || e.tagName); })()`);
    await s.shot("enhance-paper-6-narrow.png");
    check("a_narrow_panel_cuts_nothing_off", narrow.length === 0, { narrow });

    // ---- looked at already, and a message without a button -----------------------------------------
    await card(open.find((k) => !likely.some((x) => x.object === k.object)).object);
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
