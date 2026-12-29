// End-to-end check of the models as the person sees them (docs/design/plan-0.3.1.md, *The main AI
// page*): the state of each from its last answer or fault, the "!" that says what to do, the panel
// behind the pencil with the change of a key, and the menu of the chat, which has the ticked models
// only and follows the page at once.
//
//   node e2e/model-states.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The services are made up and run on this computer.

import { sleep, suite } from "./lib.mjs";
import { madeUpService } from "./lib/services.mjs";

await suite("model-states", async (t) => {
  const { check } = t;
  process.env.EP_KEYSTORE = "memory";
  delete process.env.EP_LLM_DIR;
  process.env.EP_MODELS_DIR = t.dir("no-models");
  const one = await madeUpService({ key: "key-one", models: { alpha: "works", limited: "limit", poor: "works" } });
  const two = await madeUpService({ key: null, models: { beta: "works" } });
  const s = await t.launch({ args: [t.paper("arxiv-2111.12066v2.pdf")] });
  const has = (sel, ms = 8000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false);
  const gone = (sel, ms = 8000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? null : true`, ms).catch(() => false);
  const click = (sel, text = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`);
  const type = (field, text) => s.js(`(() => { const e = document.querySelector('.edit-model [data-field="${field}"]'); e.value = ${JSON.stringify(text)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
  const state = () => s.call("inference.models", null);
  const becomes = async (f, ms = 8000) => {
    let x;
    for (const end = Date.now() + ms; Date.now() < end; await sleep(150)) if (f((x = await state()))) return x;
    return x;
  };
  const card = (m) => `.ai-card[data-model="${m}"]`;
  const CARD = (m) => `(() => { const e = document.querySelector('${card(m)}'); return e && { dot: e.querySelector(".ai-dot").dataset.state, run: e.querySelector(".ep-run-dot").dataset.run, words: e.querySelector(".ai-fault")?.getAttribute("aria-label") ?? "", tip: e.querySelector(".ai-fault")?.dataset.tip ?? "", seen: e.querySelector(".ai-fault")?.textContent ?? "", line: e.querySelector(".ai-card-text .muted").textContent, on: e.querySelector(".ai-chat input").checked }; })()`;
  const shows = async (m, dot, ms = 8000) => (await s.until(`(() => { const c = ${CARD(m)}; return c?.dot === ${JSON.stringify(dot)} ? c : null; })()`, ms).catch(() => null)) ?? (await s.js(CARD(m))) ?? {};
  const settings = async () => {
    if (!(await s.js(`!!document.querySelector(".settings")`))) await s.key(",", { ctrl: true });
    await has(".settings-tab[data-page=llm]");
    await click('.settings-tab[data-page="llm"]');
    return has(".settings-page:not([hidden]) .ai-card");
  };
  const leave = async () => (await s.press("Escape", "Escape", 27), gone(".settings"));
  const tick = (m) => s.js(`document.querySelector('${card(m)} .ai-chat input').click()`);
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 25000);
    // No work of the app's own asks a model meanwhile: only what this test does counts.
    const own = { digest: "off", links: "off", sorting: "off", reading: "off", explain: "off", translate: "off" };
    await s.call("inference.choose", { runs: "local", routes: own });
    const a = await s.call("inference.add_server", { kind: "openai", name: "One", address: one.address, key: "key-one" });
    await s.call("inference.set_server_models", { id: a.id, models: ["alpha", "limited", "poor"] });
    const b = await s.call("inference.add_server", { kind: "openai", name: "Two", address: two.address });
    await s.call("inference.set_server_models", { id: b.id, models: ["beta"] });
    const to = { alpha: `${a.id}/alpha`, limited: `${a.id}/limited`, poor: `${a.id}/poor`, beta: `${b.id}/beta` };
    await s.call("inference.choose", { runs: "local", chat: [to.alpha, to.beta], chat_model: to.alpha, routes: { ...own, notes: to.limited } });
    await s.js(`location.reload()`);
    await sleep(1500);
    await s.until(`document.querySelector(".topbar") ? true : null`, 20000);

    // ---- the states -------------------------------------------------------------------------------
    const quiet = one.asked.length + two.asked.length;
    await settings();
    const fresh = await shows("alpha", "untested");
    check("opening_the_page_tests_nothing", fresh.run === "off" && fresh.words === "" && one.asked.length + two.asked.length === quiet, { fresh });
    for (const m of ["alpha", "limited"]) await s.call("inference.check_server_model", { id: a.id, model: m });
    const good = await shows("alpha", "working");
    const busy = await shows("limited", "busy");
    await s.shot("states-1-limit.png");
    check("a_limit_is_amber_and_says_when", good.run === "ok" && good.words === "" && busy.run === "limit" && busy.seen === "!" && /limit is reached/.test(busy.tip) && /free again at/.test(busy.tip) && busy.words.startsWith("limited: "), { good, busy });
    const tile = await s.js(`(() => { const e = document.querySelector('.work-tile[data-kind="notes"]'); return { fault: e.querySelector(".ai-fault")?.dataset.tip ?? null, icon: !!e.querySelector(".work-head svg"), others: document.querySelectorAll(".work-tile .ai-fault").length }; })()`);
    check("the_work_of_a_faulty_model_is_marked", tile.fault === busy.tip && tile.icon && tile.others === 1, { tile });
    // Its explanation by keyboard (the window may not be in front), and the panel at the right place.
    await s.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    await s.js(`document.querySelector('.ai-dot').scrollIntoView({ block: "center" }); document.querySelector('${card("limited")} .ai-fault').focus({ focusVisible: true })`);
    // The page moved under a mouse that rests: that is no reason to take the explanation away.
    await s.js(`document.querySelector(".settings").dispatchEvent(new PointerEvent("pointerover", { bubbles: true }))`);
    const tip = await s.until(`document.querySelector(".ep-tooltip:not([hidden])")?.textContent || null`, 3000).catch(() => null);
    await s.shot("states-2-explained.png");
    await s.press("Enter", "Enter", 13);
    await s.js(`document.querySelector(".edit-model") || document.activeElement.click()`);
    await has(".edit-model .edit-fault");
    const mend = await s.js(`({ focus: document.activeElement?.textContent.trim(), says: document.querySelector(".edit-fault").textContent, card: document.querySelector('${card("limited")}').dataset.editing })`);
    await s.shot("states-3-edit-limit.png");
    check("the_mark_explains_and_opens_what_helps", /limit is reached/.test(tip ?? "") && mend.focus === "Try again" && mend.card === "true", { tip, mend });
    one.models.limited = "works";
    await click(".edit-fault button", "Try again");
    const free = await shows("limited", "working", 15000);
    check("try_again_ends_the_fault", free.dot === "working" && (await gone(".edit-fault")), { free });
    await s.press("Escape", "Escape", 27);
    const closed = await gone(".edit-model");
    const back = await s.js(`({ settings: !!document.querySelector(".settings"), pencil: document.activeElement?.matches("[data-edit]") })`);
    check("escape_closes_the_panel_alone", closed === true && back.settings && back.pencil, back);

    // ---- an account without credit, a server that is off ------------------------------------------
    one.models.poor = "credit";
    await s.call("inference.check_server_model", { id: a.id, model: "poor" });
    const poor = await shows("poor", "credit");
    const shared = await shows("alpha", "credit");
    await s.shot("states-4-credit.png");
    check("no_credit_counts_for_every_model_of_the_service", poor.run === "limit" && /no credit left/.test(poor.tip) && shared.tip === poor.tip, { poor, shared });
    one.models.poor = "works";
    await s.call("inference.check_server_model", { id: a.id, model: "poor" });
    await shows("poor", "working");
    two.models.beta = "gone";
    await s.call("inference.check_server_model", { id: b.id, model: "beta" });
    const silent = await shows("beta", "silent");
    two.models.beta = "works";
    await s.call("inference.check_server_model", { id: b.id, model: "beta" });
    check("a_server_that_does_not_answer_is_red", silent.run === "failed" && silent.tip.length > 10, { silent });

    // ---- the key ----------------------------------------------------------------------------------
    one.key = "key-two";
    await s.call("inference.check_server_model", { id: a.id, model: "alpha" });
    const refused = await shows("alpha", "key");
    const both = await s.js(CARD("limited"));
    check("a_refused_key_is_red_for_all_its_models", refused.run === "failed" && refused.tip === "The key was not accepted. Change it under Edit." && both.tip === refused.tip, { refused, both });
    await click(`${card("alpha")} .ai-fault`);
    await has('.edit-model [data-field="key"]');
    const panel = await s.js(`({ focus: document.activeElement?.textContent.trim(), field: document.querySelector('.edit-model [data-field="key"]').value, says: document.querySelector(".edit-key").textContent, html: document.querySelector(".edit-model").outerHTML.includes("key-one") })`);
    await s.shot("states-5-edit-key.png");
    check("the_kept_key_is_never_shown", panel.field === "" && !panel.html && /Used by 3 models/.test(panel.says), { panel });
    await type("key", "key-wrong");
    await click(".edit-model button[type=submit]");
    const why = await s.until(`document.querySelector(".edit-model .connect-trouble")?.textContent ?? null`, 15000).catch(() => null);
    await s.shot("states-6-bad-key.png");
    one.key = "key-one";
    const old = await s.call("inference.check_server_model", { id: a.id, model: "alpha" });
    check("a_key_that_is_not_taken_leaves_the_old_one", /not accepted/.test(why ?? "") && old.checks.alpha.ok === true, { why, checks: old.checks });
    one.key = "key-two";
    const before = await state();
    await type("key", "key-two");
    await click(".edit-model button[type=submit]");
    await gone(".edit-model", 15000);
    const renewed = await shows("alpha", "working", 15000);
    const after = await state();
    check("a_good_key_keeps_the_work_and_the_ticks", renewed.dot === "working" && one.keys.at(-1) === "key-two" && JSON.stringify([after.chat, after.routes]) === JSON.stringify([before.chat, before.routes]), { renewed, chat: after.chat });

    // ---- another address: the kept key does not go there -------------------------------------------
    const three = await madeUpService({ key: "key-three", models: { alpha: "works" } });
    try {
      await click(`${card("alpha")} [data-edit]`);
      await has('.edit-model [data-field="port"]');
      const kept = await s.js(`document.querySelector(".edit-key").textContent`);
      await type("port", new URL(three.address).port);
      const asks = await s.until(`(() => { const e = document.querySelector('.edit-model [data-field="key"]'); return e ? { value: e.value, says: document.querySelector(".edit-key").textContent, shut: document.querySelector(".edit-model [type=submit]").disabled } : null; })()`, 3000).catch(() => null);
      await s.shot("states-7-address.png");
      const refusedByEngine = await s.call("inference.change_server", { id: a.id, address: three.address }).then((r) => r, (e) => ({ error: String(e?.message ?? e) }));
      check("a_kept_key_is_not_sent_to_another_address", /Key kept/.test(kept) && asks?.value === "" && asks.shut && /not sent there/.test(asks.says) && !!refusedByEngine?.error && three.keys.length === 0, { kept, asks, refusedByEngine, keys: three.keys });
      await click(".edit-actions button", "Cancel");
    } finally {
      three.close();
    }

    // ---- the menu of the chat -----------------------------------------------------------------------
    await leave();
    await s.key("a", { ctrl: true, shift: true });
    await has(".chat-ask textarea");
    const MENU = `[...document.querySelectorAll('.chat-models [role="menuitemradio"]')].map((e) => ({ name: e.querySelector(".chat-model-text span").textContent, where: e.querySelector(".chat-model-text .muted").textContent, on: e.getAttribute("aria-checked"), icon: !!e.querySelector(".ai-tile svg"), dot: !!e.querySelector(".ep-run-dot"), fault: e.querySelector(".ai-fault")?.textContent ?? "" }))`;
    const menu = async () => {
      if (!(await s.js(`!!document.querySelector(".chat-models")`))) await click(".chat-ask .chat-model");
      await has(".chat-models");
      return { items: await s.js(MENU), last: await s.js(`document.querySelector(".chat-models").lastElementChild.textContent.trim()`) };
    };
    const button = () => s.js(`document.querySelector(".chat-model-name").textContent`);
    const first = await menu();
    await s.shot("states-8-menu.png");
    check("the_menu_has_the_ticked_models_only", first.items.map((x) => x.name).join() === "alpha,beta" && first.items.map((x) => x.on).join() === "true,false" && first.items.every((x) => x.icon && x.dot && /This computer/.test(x.where)) && first.last === "Choose models", first);
    // Each menu of the composer stands on its button: wide and narrow, light and dark, normal and large text.
    await click(".chat-ask .chat-model");
    const over = async (button, menu) => {
      await s.js(`document.querySelector(${JSON.stringify(button)}).focus()`);
      await click(button);
      await has(menu);
      await sleep(150);
      return s.js(`(() => { const b = document.querySelector('${button}').getBoundingClientRect(), e = document.querySelector('${menu}'), m = e.getBoundingClientRect();
        const names = [...e.querySelectorAll(".chat-model-text span:first-child, .ep-menu-label")];
        return { gap: Math.round(b.top - m.bottom), beside: Math.round(Math.min(Math.abs(b.right - m.right), Math.abs(b.left - m.left))), inside: m.left >= 0 && m.top >= 0 && m.right <= innerWidth, cut: names.some((x) => x.scrollWidth > x.clientWidth + 1), open: document.querySelector('${button}').getAttribute("aria-expanded") }; })()`);
    };
    const stands = (r) => r.gap >= 0 && r.gap <= 6 && r.beside <= 1 && r.inside && !r.cut && r.open === "true";
    const splitter = `(() => { const r = document.querySelector(".side.right").previousElementSibling.getBoundingClientRect(); return { x: r.left + r.width / 2, y: 400 }; })()`;
    const pull = async (by) => {
      const at = await s.js(splitter);
      for (const [type, x] of [["mousePressed", at.x], ["mouseMoved", at.x + by / 2], ["mouseMoved", at.x + by], ["mouseReleased", at.x + by]]) await s.send("Input.dispatchMouseEvent", { type, x, y: at.y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
      await sleep(300);
    };
    const theme = await s.js(`document.documentElement.dataset.theme ?? null`);
    const placed = [];
    for (const [width, by] of [["wide", -500], ["narrow", 1000]]) {
      await pull(by);
      for (const look of ["light", "dark"])
        for (const text of ["100%", "150%"]) {
          await s.js(`(document.documentElement.dataset.theme = "${look}", document.documentElement.style.fontSize = "${text}", true)`);
          const models = await over(".chat-ask .chat-model", ".chat-models");
          await s.shot(`states-menu-${width}-${look}-${parseInt(text)}.png`);
          await s.press("Escape", "Escape", 27);
          const back = (await gone(".chat-models")) && (await s.js(`document.activeElement.className`)) === "chat-model";
          let ways = null;
          if (await s.js(`document.querySelector(".chat-mode-pick").offsetWidth > 0`)) {
            ways = await over(".chat-ask .chat-mode-pick", ".ep-menu");
            await s.shot(`states-ways-${width}-${look}-${parseInt(text)}.png`);
            await s.press("Escape", "Escape", 27);
            await gone(".ep-menu");
          }
          const row = await s.js(`(() => { const all = [...document.querySelectorAll(".chat-tools button")].filter((x) => x.offsetWidth > 0 && !x.closest(".chat-models")); return all.every((x) => x.scrollWidth <= x.clientWidth + 1) && all.every((x, i) => i === 0 || x.getBoundingClientRect().left >= all[i - 1].getBoundingClientRect().right - 1); })()`);
          placed.push({ width, look, text, row, panel: await s.js(`Math.round(document.querySelector(".chat-ask").offsetWidth)`), models, ways, back });
        }
    }
    await s.js(`(document.documentElement.style.fontSize = "", ${theme === null ? "delete document.documentElement.dataset.theme" : `document.documentElement.dataset.theme = "${theme}"`}, true)`);
    // A press beside it closes it, as every menu.
    await click(".chat-ask .chat-model");
    await has(".chat-models");
    const beside = await s.js(`(() => { const r = document.querySelector(".chat-ask textarea").getBoundingClientRect(); return { x: r.left + 20, y: r.top + r.height / 2 }; })()`);
    for (const type of ["mousePressed", "mouseReleased"]) await s.send("Input.dispatchMouseEvent", { type, ...beside, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
    const shut = await gone(".chat-models");
    check("a_menu_of_the_composer_stands_on_its_button", placed.length === 8 && placed.every((p) => stands(p.models) && p.back && p.row && (!p.ways || stands(p.ways))) && placed.some((p) => p.ways) && placed.some((p) => !p.ways) && shut, { placed, shut });
    await menu();
    /** Ask, and the model that was asked last. */
    const ask = async (q) => {
      const turns = await s.js(`document.querySelectorAll(".chat-turn .chat-answer").length`);
      await s.js(`document.querySelector(".chat-ask textarea").focus()`);
      await s.send("Input.insertText", { text: q });
      await s.press("Enter", "Enter", 13);
      return s.until(`(() => { if (document.querySelector(".chat-panel .spinner") || document.querySelector(".chat-ask .chat-send.stop")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")]; return a.length > ${turns} && a.at(-1).textContent.trim() ? a.at(-1).textContent : null; })()`, 60000).catch(() => null);
    };
    await s.until(`(async () => { const l = await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "knowledge.index_status", input: { scope: null }, deadlineMs: null, approved: [] }); return l?.some((x) => x.passages > 5) || null; })()`, 60000);
    await click('.chat-models [role="menuitemradio"]', "beta");
    const chosen = await becomes((x) => x.now.chat === to.beta);
    one.asked.length = two.asked.length = 0;
    const said = await ask("What does the model predict?");
    check("the_picked_model_answers", chosen.now.chat === to.beta && !!said && two.asked.length > 0 && one.asked.length === 0 && (await button()) === "beta", { said: said?.slice(0, 100), one: one.asked, two: two.asked });

    // Unticked while the chat is open: the messages stay, another ticked model goes on, one line says so.
    await settings();
    await tick("beta");
    await becomes((x) => x.chat.length === 1);
    await leave();
    const line = await s.until(`document.querySelector(".chat-moved")?.textContent ?? null`, 5000).catch(() => null);
    const kept = await s.js(`document.querySelectorAll(".chat-turn .chat-answer").length`);
    const only = await menu();
    await s.shot("states-9-moved.png");
    await click(".chat-ask .chat-model");
    check("an_open_chat_moves_on_and_says_so", /beta is not among the Chat models any more\. alpha answers now\./.test(line ?? "") && kept === 1 && only.items.length === 1 && only.last === "Choose models" && (await button()) === "alpha", { line, kept, only });
    one.asked.length = two.asked.length = 0;
    await ask("And what is it compared with?");
    check("only_a_ticked_model_is_asked", one.asked.length > 0 && two.asked.length === 0 && (await gone(".chat-moved", 3000)), { one: one.asked, two: two.asked });
    const refusal = await s.call("orchestration.chat", { question: "x", scope: { papers: [(await s.call("workspace.list_papers", {}))[0].id] }, model: to.beta }).then((r) => r, (e) => ({ error: String(e?.message ?? JSON.stringify(e)) }));
    check("the_engine_refuses_a_model_that_is_not_ticked", !!refusal?.error && two.asked.length === 0, { refusal });

    // The model that was asked fails: the chat says why, and no other one answers for it.
    one.models.alpha = "credit";
    two.asked.length = 0;
    const failed = await ask("Which data were used?");
    await s.shot("states-9-failed.png");
    check("a_failed_answer_says_why", /The model did not answer\..*no credit left/.test(failed ?? "") && !/No language model/.test(failed) && two.asked.length === 0, { said: failed?.slice(0, 300), two: two.asked });

    // None ticked.
    await settings();
    await tick("alpha");
    await becomes((x) => x.chat.length === 0);
    await leave();
    await has(".chat-panel .no-model");
    await s.js(`document.querySelector(".chat-ask textarea").focus()`);
    await s.send("Input.insertText", { text: "Is anyone there?" });
    one.asked.length = two.asked.length = 0;
    await s.press("Enter", "Enter", 13);
    await sleep(500);
    const none = await s.js(`({ says: document.querySelector(".chat-panel .no-model").textContent, shut: document.querySelector(".chat-ask .chat-send").disabled, turns: document.querySelectorAll(".chat-turn .chat-answer").length })`);
    await s.shot("states-10-none.png");
    check("without_a_ticked_model_nothing_is_sent", /No model is ticked for Chat/.test(none.says) && /Choose models/.test(none.says) && none.shut && none.turns === 3 && one.asked.length + two.asked.length === 0, { none });
    await click(".chat-panel .no-model button");
    await has(".settings-page:not([hidden]) .ai-card");

    // ---- taken off the list ------------------------------------------------------------------------
    await s.until(`document.querySelector('${card("limited")} .ai-chat input:not(:disabled)') ? true : null`, 5000);
    await tick("limited");
    const last = await becomes((x) => x.chat.length === 1);
    await click(`${card("limited")} [data-edit]`);
    await has(".edit-actions");
    await click(".edit-actions button", "Remove");
    const asked = await s.until(`document.querySelector(".edit-ask")?.textContent ?? null`, 3000).catch(() => null);
    await s.shot("states-11-remove.png");
    await click(".edit-ask button", "Remove");
    const less = await becomes((x) => x.servers[0].models.length === 2);
    check("removing_asks_once_and_names_the_work", /Remove limited\?/.test(asked ?? "") && /Chat answers, Notes/.test(asked ?? "") && less.servers[0].models.join() === "alpha,poor" && (await gone(card("limited"), 5000)) === true, { asked, chat: last.chat, models: less.servers[0].models });
  } finally {
    await s.close();
    one.close();
    two.close();
  }
});
