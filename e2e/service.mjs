// End-to-end check of a connected service (docs/design/plan-0.3.1.md, phases 1 and 1b): it does
// everything, or what the page *AI model* says; its model is tried on made-up equations; a paper has
// a limit. The page: three modes with their own models, the models ticked for the chat, one for each task.
//
//   node e2e/service.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The service is a stand-in on this computer. EP_E2E_SLOW=1 also plays a slow model, which takes
// some minutes because the check measures real time.

import { sleep, suite } from "./lib.mjs";
import { readsRight, standInModel } from "./lib/model.mjs";

const KINDS = ["chat", "reading", "explain", "digest", "links", "notes", "sorting", "translate", "equations"];
await suite("service", async (t) => {
  const { check, report } = t;
  process.env.EP_KEYSTORE = "memory";
  delete process.env.EP_LLM_DIR;
  process.env.EP_MODELS_DIR = t.dir("no-models");
  const model = await standInModel({ answer: readsRight() });
  const s = await t.launch({ args: [t.paper("arxiv-2111.12066v2.pdf")] });
  const has = (sel, ms = 8000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false);
  const click = (sel, text = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`);
  const type = (field, text) => s.js(`(() => { const e = document.querySelector('.connect [data-field="${field}"]'); e.value = ${JSON.stringify(text)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
  const choose = (v, field = "provider") => s.js(`(() => { const e = document.querySelector('.connect [data-field="${field}"]'); e.value = "${v}"; e.dispatchEvent(new Event("change", { bubbles: true })); return e.value === "${v}"; })()`);
  const state = () => s.call("inference.models", null);
  const open = async () => {
    await s.key(",", { ctrl: true });
    await click('.settings-tab[data-page="llm"]');
    await has(".settings-page:not([hidden]) .mode-cards");
  };
  const unfold = () => s.js(`document.querySelector('.ai-more[data-more="more"]').open = true`);
  /** The line about the model for equations, once it says one of these. */
  const fit = (which, ms = 90000) => s.until(`(() => { const e = document.querySelector(".work-tile[data-kind=equations] .equation-model"); return ${JSON.stringify(which)}.includes(e?.dataset.fit) ? { fit: e.dataset.fit, says: e.querySelector("span[role=status]").textContent, links: e.querySelector(".equation-links")?.textContent ?? "" } : null; })()`, ms).catch(() => null);
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 25000);

    // ---- everything ------------------------------------------------------------------------------
    await open();
    await click("[data-add]");
    await has(".connect-service");
    await click('.connect-service[data-way="key"]');
    await has('.connect [data-field="provider"]');
    await choose("other");
    await has('.connect [data-field="address"]');
    await type("address", `${model.address}/v1`);
    await click(".connect button[type=submit]");
    await has('.connect[data-stage="model"] .connect-model', 15000);
    await s.js(`document.querySelector('.connect-model input[value="stand-in"]').click()`);
    const before = await s.js(`({ all: document.querySelector('.connect-work input[value="all"]').checked, says: document.querySelector(".sends-pictures")?.textContent ?? "" })`);
    await s.shot("service-1-everything.png");
    check("everything_is_chosen_and_says_that_pictures_are_sent", before.all && /Pictures of equations are sent/.test(before.says) && /a few requests/.test(before.says), before);
    await click(".connect button[type=submit]");
    await has('.connect[data-stage="done"]', 15000);
    const now = await state();
    const to = `${now.servers[0].id}/stand-in`;
    check("a_new_service_does_every_kind_of_work", now.runs === "local" && KINDS.every((k) => now.routes[k] === to && now.now[k] === to), { runs: now.runs, routes: now.routes });
    await click(".connect-actions button", "Done");
    await has(".ai-card");
    const good = await fit(["suitable", "mistakes", "slow", "fault"]);
    await s.shot("service-2-suitable.png");
    const pictures = model.asked.filter((a) => a.body.messages.some((m) => Array.isArray(m.content)));
    const kept = (await state()).servers[0].checks["stand-in"].equations;
    check("a_model_that_reads_right_is_suitable", good?.fit === "suitable" && kept?.fit === "suitable" && kept.right === 4 && kept.keeps_meaning && /^Good enough for connections/.test(good.links), { good, kept, requests: pictures.length });
    report.requests_of_the_check = pictures.length;

    // ---- wrong, broken, and slow -----------------------------------------------------------------
    const again = async (answer, which, ms) => {
      model.answer = answer;
      await click(".work-tile[data-kind=equations] .equation-model button", "Check");
      await fit(["trying"], 5000);
      return fit(which, ms);
    };
    const wrong = await again(({ system }) => (system.startsWith("You copy") ? "```latex\nx+y\n```" : "SAME"), ["suitable", "mistakes", "slow", "fault"]);
    await s.shot("service-3-mistakes.png");
    check("a_model_that_reads_wrong_makes_mistakes", wrong?.fit === "mistakes" && /^Not good enough for connections/.test(wrong.links), { wrong });
    // Its only fault is a comma that is not printed: too many mistakes for the list, the same meaning.
    const comma = await again(readsRight((x) => x, (x) => `${x},`), ["suitable", "mistakes", "slow", "fault"]);
    const meant = (await state()).servers[0].checks["stand-in"].equations;
    await s.shot("service-3-only-style.png");
    check("faults_of_style_are_good_enough_for_connections", comma?.fit === "mistakes" && meant.keeps_meaning && /^Good enough for connections/.test(comma.links), { comma, meant });
    model.fails = { status: 401, message: "Incorrect API key provided" };
    const broken = await again(readsRight(), ["suitable", "mistakes", "slow", "fault"]);
    await s.shot("service-4-fault.png");
    const still = (await state()).servers[0].checks["stand-in"].equations;
    check("a_fault_of_the_service_is_no_verdict", broken?.fit === "fault" && /401|key/i.test(broken.says) && still?.fit === "mistakes", { broken, still });
    model.fails = null;
    if (process.env.EP_E2E_SLOW) {
      model.waits = 32000;
      const slow = await again(readsRight(), ["suitable", "mistakes", "slow", "fault"], 300000);
      model.waits = 0;
      check("a_model_that_takes_long_is_too_slow", slow?.fit === "slow", { slow });
    }

    // ---- one model for each task, several in the chat ----------------------------------------------
    model.answer = readsRight();
    const pickWork = (kind, v) => s.js(`(() => { const e = document.querySelector('.work-tile[data-kind="${kind}"] select'); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event("change", { bubbles: true })); return e.value; })()`);
    /** The choices, once they are as wanted. */
    const becomes = async (f, ms = 8000) => {
      let x;
      for (const end = Date.now() + ms; Date.now() < end; await sleep(150)) if (f((x = await state()))) return x;
      return x;
    };
    const tiles = await s.js(`[...document.querySelectorAll(".work-tile")].map((r) => ({ kind: r.dataset.kind, name: r.querySelector("strong").textContent, line: r.querySelector("span.muted").textContent, value: r.querySelector("select").value }))`);
    check("every_other_kind_of_work_has_its_model", tiles.length === KINDS.length - 1 && tiles.every((r) => r.name && r.line.length > 20 && r.value === to), { tiles });
    await pickWork("notes", "off");
    const less = await becomes((x) => x.now.notes === "off");
    check("what_is_switched_off_leaves_the_rest", less.runs === "local" && KINDS.filter((k) => k !== "notes").every((k) => less.now[k] === to), { now: less.now });

    // A second model at home, and a service elsewhere: it is never asked here, the page says so.
    await s.call("inference.set_server_models", { id: now.servers[0].id, models: ["stand-in", "second"] });
    // It answers again: the refused key of before is forgotten.
    await s.call("inference.check_server_model", { id: now.servers[0].id, model: "stand-in" });
    const away = await s.call("inference.add_server", { kind: "openai", name: "Example", address: "https://api.example.com/v1" });
    await s.call("inference.set_server_models", { id: away.id, models: ["example-model"] });
    const reopen = async () => {
      await s.press("Escape", "Escape", 27);
      await sleep(200);
      await s.js(`location.reload()`);
      await sleep(1500);
      await s.until(`document.querySelector(".topbar") ? true : null`, 20000);
      await open();
      await has(".mode-card input:not([aria-disabled=true])");
    };
    await reopen();
    const CARDS = `[...document.querySelectorAll(".ai-card")].map((r) => ({ model: r.dataset.model, state: r.querySelector(".ai-dot").textContent, about: r.querySelector(".ai-card-text .muted").textContent, on: r.querySelector(".ai-chat input").checked, side: r.closest(".ai-side")?.querySelector("h4").textContent ?? "" }))`;
    const pickMode = async (m) => {
      await s.js(`document.querySelector('.mode-card input[value="${m}"]').click()`);
      await becomes((x) => x.runs === m);
      await s.until(`document.querySelector('.mode-card input[value="${m}"]:checked') && ${JSON.stringify(m)} === (document.querySelector(".one-model") ? "local" : ${JSON.stringify(m)}) ? true : null`, 5000).catch(() => null);
      await sleep(200);
      return s.js(CARDS);
    };
    const atHome = await pickMode("local");
    check("local_has_no_service_elsewhere", atHome.length === 2 && atHome.every((x) => /^This computer/.test(x.about) && /Free/.test(x.about) && x.side === "") && atHome[0].on && !atHome[1].on && atHome[0].state === "Working" && atHome[1].state === "Not tested yet", { atHome });
    const drawn = await s.js(`({ sides: new Set([...document.querySelectorAll(".ai-card")].map((e) => Math.round(e.getBoundingClientRect().top))).size, cards: new Set([...document.querySelectorAll(".mode-card")].map((e) => Math.round(e.getBoundingClientRect().top))).size, add: document.querySelector("[data-add]").getBoundingClientRect().bottom <= document.querySelector(".ai-card").getBoundingClientRect().top })`);
    check("the_usual_window_has_cards_and_the_modes_side_by_side", drawn.sides === 1 && drawn.cards === 1 && drawn.add, { drawn });
    await s.js(`document.querySelectorAll(".ai-chat input")[1].click()`);
    const both = await becomes((x) => x.chat.length === 2);
    const second = `${now.servers[0].id}/second`;
    await s.call("inference.choose", { chat_model: second });
    const turned = await state();
    check("the_chat_has_several_models_and_keeps_the_one_chosen_last", both.chat.join() === [to, second].join() && both.now.chat === to && turned.now.chat === second && turned.chat.join() === both.chat.join() && turned.now.digest === to, { both: both.chat, turned: turned.chat, now: turned.now });
    await s.shot("service-6-local.png");
    const services = await pickMode("api");
    const api = await state();
    check("api_has_the_services_with_its_own_choices", services.length === 1 && services[0].about === "Example" && services[0].state === "Not tested yet" && api.now.chat === `${away.id}/example-model` && !api.now.equations, { services, now: api.now });
    await s.shot("service-6-api.png");
    const every = await pickMode("hybrid");
    check("hybrid_has_all_in_two_columns", every.length === 3 && every.map((x) => x.side).join() === "Online,Local,Local", { every });
    await s.shot("service-6-hybrid.png");
    await pickMode("local");
    const same = await state();
    check("each_mode_keeps_its_choices", JSON.stringify([same.chat, same.routes, same.now]) === JSON.stringify([turned.chat, turned.routes, turned.now]), { was: turned.now, is: same.now });

    // The menu of the chat has the ticked ones only; the one picked there is where new chats begin.
    await s.press("Escape", "Escape", 27);
    await sleep(200);
    await s.key("a", { ctrl: true, shift: true });
    await has(".chat-ask .chat-model");
    await click(".chat-ask .chat-model");
    const MENU = `[...document.querySelectorAll('.chat-models [role="menuitemradio"]')].map((b) => [b.querySelector(".chat-model-text span").textContent, b.getAttribute("aria-checked")])`;
    const menu = await s.until(`document.querySelector(".chat-models") ? ${MENU} : null`, 5000).catch(() => null);
    await s.shot("service-7-chat-menu.png");
    await click('.chat-models [role="menuitemradio"]', "stand-in");
    const picked = await becomes((x) => x.now.chat === to);
    check("the_menu_of_the_chat_has_the_ticked_models", JSON.stringify(menu) === JSON.stringify([["stand-in", "false"], ["second", "true"]]) && picked.now.chat === to && picked.chat.length === 2, { menu, chat: picked.chat });
    await open();

    // One for all.
    await pickWork("digest", `${now.servers[0].id}/second`);
    await becomes((x) => x.now.digest.endsWith("/second"));
    const named = await s.js(`document.querySelector(".one-model-use").textContent`);
    await click(".one-model button", "Use one model for all");
    const one = await becomes((x) => x.chat.length === 1);
    const hidden = await s.until(`document.querySelector(".one-model button") ? null : true`, 5000).catch(() => false);
    check("one_model_for_all", one.chat[0] === to && one.now.digest === to && one.now.notes === "off" && hidden === true && /stand-in/.test(named), { now: one.now, hidden, named });

    // By keyboard: an arrow goes to the next mode.
    await s.js(`document.querySelector('.mode-card input[value="local"]').focus()`);
    await s.press("ArrowRight", "ArrowRight", 39);
    const moved = await becomes((x) => x.runs === "hybrid");
    const focused = await s.js(`document.activeElement?.value`);
    check("the_modes_go_by_keyboard", moved.runs === "hybrid" && focused === "hybrid", { runs: moved.runs, focused });

    // ---- the page in the five themes, wide and narrow with large letters ---------------------------
    const spilled = [];
    for (const [w, h] of [[1300, 950], [800, 700]]) {
      await s.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
      for (const theme of ["light", "dark", "sepia", "night", "contrast"]) {
        await s.js(`document.documentElement.dataset.theme = "${theme}"; document.documentElement.style.fontSize = "${w === 800 ? "150%" : ""}"`);
        await sleep(200);
        const bad = await s.js(`(() => { const box = document.querySelector(".llm"), b = box.getBoundingClientRect(); return [...box.querySelectorAll("*")].filter((e) => { const r = e.getBoundingClientRect(); return !e.classList.contains("sr-only") && r.width > 0 && (r.right > b.right + 1 || r.left < b.left - 1); }).slice(0, 3).map((e) => e.className || e.tagName); })()`);
        if (bad.length) spilled.push({ w, theme, bad });
        for (const [at, sel] of [["top", ".mode-cards"], ["cards", ".ai-head"], ["work", ".work-tiles"]]) {
          await s.js(`document.querySelector("${sel}").scrollIntoView({ block: "start" })`);
          await s.shot(`service-page-${at}-${theme}-${w}.png`);
        }
      }
    }
    await s.send("Emulation.clearDeviceMetricsOverride", {});
    await s.js(`document.documentElement.style.fontSize = ""; document.documentElement.dataset.theme = "light"`);
    check("the_page_fits_in_every_theme", spilled.length === 0, { spilled });

    // ---- a server that is in use is removed ---------------------------------------------------------
    await pickMode("local");
    await unfold();
    await s.js(`document.querySelector('.ai-more [aria-label="Edit Example"]').click()`);
    await has(".edit-actions");
    await click(".edit-actions button", "Remove");
    await has(".edit-ask");
    await click(".edit-ask button", "Remove");
    const without = await becomes((x) => x.servers.length === 1);
    await pickMode("api");
    const emptied = await s.until(`document.querySelector(".ai-empty")?.textContent ?? null`, 5000).catch(() => null);
    const none = await state();
    await s.shot("service-8-empty.png");
    check("a_removed_server_leaves_its_mode_empty", without.now.chat === to && /No models here yet/.test(emptied ?? "") && !none.now.chat, { emptied, now: none.now });
    await pickMode("local");

    // ---- the limit -------------------------------------------------------------------------------
    await unfold();
    const usual = await s.js(`document.querySelector(".paper-limit [aria-checked=true]").textContent`);
    await click(".paper-limit [role=radio]", "Low");
    await s.until(`document.querySelector(".paper-limit")?.textContent.includes("30k") || null`, 5000).catch(() => null);
    const low = (await state()).paper_limit;
    await click(".paper-limit [role=radio]", "Number");
    await has(".paper-limit input[type=number]");
    await s.js(`(() => { const e = document.querySelector(".paper-limit input"); e.value = "55000"; e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
    await sleep(500);
    const own = (await state()).paper_limit;
    check("the_limit_of_a_paper_is_chosen_here", usual === "Normal" && low === 30000 && own === 55000, { usual, low, own });

    // ---- it fits: a narrow window, large text, both themes ---------------------------------------
    const spills = [];
    for (const theme of ["Light", "Dark"]) {
      await s.press("Escape", "Escape", 27);
      await sleep(200);
      await s.send("Emulation.clearDeviceMetricsOverride", {});
      await sleep(200);
      await s.theme(theme);
      if (!(await s.until(`document.documentElement.dataset.theme === "${theme.toLowerCase()}" || null`, 3000).catch(() => false))) spills.push({ theme, bad: ["the theme did not change"] });
      for (const [w, h] of [[1400, 950], [800, 500]]) {
        await s.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
        for (const size of ["100", "150"]) {
          await open();
          await s.js(`(() => { const e = [...document.querySelectorAll(".settings select")].find((x) => [...x.options].some((o) => o.value === "150")); e.value = "${size}"; e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
          await unfold();
          await has(".work-tiles");
          await sleep(300);
          const bad = await s.js(`(() => { const card = document.querySelector(".llm"), box = card.getBoundingClientRect(); return [...card.querySelectorAll("*")].filter((e) => { const r = e.getBoundingClientRect(); return !e.classList.contains("sr-only") && r.width > 0 && (r.right > box.right + 1 || r.left < box.left - 1); }).slice(0, 3).map((e) => e.className || e.tagName); })()`);
          if (bad.length) spills.push({ theme, w, size, bad });
          await s.js(`document.querySelector(".ai-more .paper-limit").scrollIntoView({ block: "end" })`);
          await s.shot(`service-limit-${theme.toLowerCase()}-${w}-${size}.png`);
          await s.press("Escape", "Escape", 27);
          await sleep(150);
        }
      }
    }
    check("the_page_fits_in_a_narrow_window_and_both_themes", spills.length === 0, { spills });
    await s.send("Emulation.clearDeviceMetricsOverride", {});

    // ---- a paper at its limit. The stand-in is on this computer, so it is never counted: the engine's
    // tests count (servers.rs); here its events are played, to see what the window does with them.
    const paper = (await s.call("workspace.list_papers", {}))[0];
    const say = (kind, data) => s.js(`window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "bus-event", payload: { kind: ${JSON.stringify(kind)}, data: ${JSON.stringify(data)}, at_ms: Date.now() } }).then(() => true)`);
    const free = (await s.call("inference.paper_use", { papers: [paper.id] }))[0];
    check("a_model_on_this_computer_costs_a_paper_nothing", free.tokens === 0 && free.limit === 55000, { free });
    await say("inference.paper_used", { paper: paper.id, tokens: 42300, about: true, limit: 100000 });
    const line = await s.until(`[...document.querySelectorAll(".ep-status-item")].map((e) => e.textContent).find((x) => x.includes("tokens used")) ?? null`, 5000).catch(() => null);
    check("the_paper_says_what_it_used", line?.trim() === "About 42k of 100k tokens used", { line });
    await say("inference.paper_limit", { id: paper.id, papers: [paper.id], limit: 100000 });
    const asks = await s.until(`document.querySelector(".ep-dialog .limit-ask") ? document.querySelector(".ep-dialog").textContent : null`, 5000).catch(() => null);
    await sleep(200);
    await s.shot("service-5-limit.png");
    await click(".ep-dialog-actions button", "Go on");
    const gone = await s.until(`document.querySelector(".ep-dialog") ? null : true`, 3000).catch(() => false);
    check("a_paper_at_its_limit_asks", /reached its limit. Go on\?/.test(asks ?? "") && asks.includes(paper.title) && gone === true, { asks, gone });
  } finally {
    await s.close();
    model.close();
  }
});
