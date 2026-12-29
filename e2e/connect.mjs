// End-to-end check of setting up AI as a person who never did it (docs/design/first-run-setup.md,
// *Connecting a service*).
//
//   node e2e/connect.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The first-run setup and Settings connect a stand-in service with the same three steps: a wrong key is
// said in plain words, a model that does not answer is not used, leaving half-way keeps nothing, and a
// button that says "Set up AI" opens the AI model page. Without a model, the parts that need one say
// so with a button that opens that page, and stop saying it once one is connected.

import { mkdirSync } from "node:fs";
import { createServer } from "node:http";

import { sleep, suite } from "./lib.mjs";

const KEY = "sk-e2e-right-key";
const MODELS = ["text-embedding-one", "writer-large", "writer-broken"];

/** A service that wants its key, lists its models and has one that does not answer. */
async function service() {
  const server = createServer((q, r) => {
    let text = "";
    q.on("data", (d) => (text += d));
    q.on("end", () => {
      const say = (status, body) => (r.writeHead(status, { "content-type": "application/json" }), r.end(JSON.stringify(body)));
      if (q.headers.authorization !== `Bearer ${KEY}`) return say(401, { error: { message: "Incorrect API key provided" } });
      if (q.method === "GET") return say(200, { data: MODELS.map((id) => ({ id })) });
      if (JSON.parse(text).model !== "writer-large") return say(429, { error: { message: "You exceeded your current quota" } });
      r.writeHead(200, { "content-type": "text/event-stream" });
      r.end(`data: ${JSON.stringify({ choices: [{ delta: { content: "Hello" }, finish_reason: "stop" }] })}\n\ndata: [DONE]\n\n`);
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { address: `http://127.0.0.1:${server.address().port}/v1`, close: () => (server.closeAllConnections(), server.close()) };
}

/** What a person does in the window `s`. */
function hands(s, api) {
  const has = (sel, ms = 8000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false);
  const click = (sel, text = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`);
  const type = (field, text) => s.js(`(() => { const e = document.querySelector('.connect [data-field="${field}"]'); e.value = ${JSON.stringify(text)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
  const trouble = () => s.until(`document.querySelector(".connect .connect-trouble strong")?.textContent ?? null`, 15000).catch(() => null);
  const choose = (v, field = "provider") => s.js(`(() => { const e = document.querySelector('.connect [data-field="${field}"]'); e.value = "${v}"; e.dispatchEvent(new Event("change", { bubbles: true })); return e.value === "${v}"; })()`);
  const state = () => s.call("inference.models", null);
  /** From the service to the list of its models. */
  const toModels = async () => {
    await has(".connect-service");
    await click('.connect-service[data-way="key"]');
    await has('.connect [data-field="provider"]');
    await choose("other");
    await has('.connect [data-field="address"]');
    await type("address", api.address);
    await type("key", KEY);
    await click(".connect button[type=submit]");
    return has('.connect[data-stage="model"] .connect-model', 15000);
  };
  const model = (name) => s.js(`document.querySelector('.connect-model input[value="${name}"]').click()`);
  return { has, click, type, choose, trouble, state, toModels, model };
}

await suite("connect", async (t) => {
  const { check } = t;
  process.env.EP_KEYSTORE = "memory";
  const api = await service();
  const s = await t.launch({ setup: true });
  const { has, click, type, choose, trouble, state, toModels, model } = hands(s, api);
  try {
    // The setup, with a wrong key first.
    for (const step of ["welcome", "look"]) {
      await has(`.setup-body[data-step="${step}"]`, 30000);
      await click(".setup-actions button[data-variant=primary]");
    }
    await has('.setup-body[data-step="ai"]');
    const WAYS = `[...document.querySelectorAll(".connect-service")].map((e) => e.dataset.way)`;
    const mode = async (m) => (await s.js(`document.querySelector('.setup .mode-card input[value="${m}"]').click()`), s.until(`document.querySelector('.setup .mode-card input[value="${m}"]:checked') ? true : null`, 5000), sleep(300));
    /** The page as it stands: how AI runs, the ways to a model, and whether one can go on without. */
    const setupPage = () => s.js(`({ runs: document.querySelector(".setup .mode-card input:checked")?.value, ways: ${WAYS}, key: !!document.querySelector('.setup [data-field="provider"]'), part: document.querySelector(".setup-ai h2")?.textContent ?? "", next: !document.querySelector(".setup-actions button[data-variant=primary]").disabled, later: [...document.querySelectorAll(".setup-actions button")].some((b) => b.textContent.includes("Not now")) })`);
    await has(".connect-service");
    await s.shot("connect-1-local.png");
    const local = await setupPage();
    check("the_setup_begins_with_how_ai_runs", local.runs === "local" && local.ways.join() === "download,here,home" && !local.next && local.later, local);
    await click('.connect-service[data-way="download"]');
    await has(".setup-llm", 10000);
    await s.shot("connect-1-download.png");
    const offered = await s.js(`({ models: document.querySelectorAll(".setup-llm").length, button: [...document.querySelectorAll(".setup-download button")].at(-1).textContent.trim(), going: document.querySelectorAll(".download-actions").length })`);
    check("nothing_is_downloaded_by_itself", offered.models > 1 && /Download|Use this model/.test(offered.button) && offered.going === 0, offered);
    await mode("hybrid");
    const first = await setupPage();
    await s.shot("connect-1-hybrid-1.png");
    await click(".setup-actions button", "Not now");
    await sleep(200);
    const then = await setupPage();
    await s.shot("connect-1-hybrid-2.png");
    check("hybrid_asks_for_both_one_after_the_other", first.key && first.ways.length === 0 && /online/.test(first.part) && then.ways.join() === "download,here,home" && /own/.test(then.part), { first, then });
    await mode("api");
    const services = await setupPage();
    check("api_goes_to_the_key", services.key && services.ways.length === 0, { services });
    await has(".connect-key");
    await sleep(100);
    const list0 = await s.js(`({ all: [...document.querySelectorAll('.connect [data-field="provider"] option')].map((o) => o.value), chosen: document.querySelector('.connect [data-field="provider"]').value, link: !!document.querySelector('.connect [data-field="address"]'), page: !!document.querySelector(".connect [data-get-key]") })`);
    await click(".connect button[type=submit]");
    await sleep(100);
    const asked = await s.js(`({ says: document.querySelector("#connect-unchosen")?.textContent ?? "", focus: document.activeElement?.dataset.field ?? null, stage: document.querySelector(".connect").dataset.stage })`);
    await s.shot("connect-2-unchosen.png");
    check("no_provider_is_chosen_beforehand", list0.all.join() === ",other,openrouter,openai,anthropic,gemini,deepseek,groq,mistral" && list0.chosen === "" && !list0.link && !list0.page && /Choose a provider first/.test(asked.says) && asked.focus === "provider" && asked.stage === "key", { list0, asked });
    const each = [];
    for (const id of list0.all.slice(1)) {
      await type("key", "sk-of-the-one-before");
      await choose(id);
      each.push(await s.js(`({ id: ${JSON.stringify(id)}, link: document.querySelector('.connect [data-field="address"]')?.placeholder ?? null, page: document.querySelector(".connect [data-get-key]")?.title ?? null, key: document.querySelector('.connect [data-field="key"]').value })`));
    }
    await choose("openai");
    // The first choice keeps a key that was pasted before it; another provider never gets it.
    check("only_other_asks_for_its_link", each[0].link === "https://api.example.com/v1" && each[0].page === null && each[0].key === "sk-of-the-one-before" && each.slice(1).every((e) => e.link === null && /^https:/.test(e.page ?? "") && e.key === ""), { each });
    const ready = await s.js(`({ steps: document.querySelectorAll(".connect-how").length, link: !!document.querySelector('.connect [data-field="address"]'), next: document.querySelector(".connect button[type=submit]").disabled })`);
    check("the_key_step_is_one_field", ready.steps === 0 && !ready.link && ready.next === true, ready);
    await s.shot("connect-2-key.png");
    // How to get a key is behind Help, for every service alike; the key typed so far stays.
    await type("key", "sk-half");
    await click(".connect-actions button", "Help");
    await has(".guide");
    const help = await s.js(`({ all: [...document.querySelectorAll(".guide-service")].map((e) => e.dataset.service), open: document.querySelectorAll(".connect-how").length, ringed: !!document.activeElement?.closest(".guide-service") })`);
    await s.shot("connect-2-help.png");
    const pages = [];
    for (const id of help.all) {
      await click(`.guide-service[data-service="${id}"]`);
      await sleep(60);
      pages.push(await s.js(`(document.querySelectorAll(".connect-how li").length >= 3) && (document.querySelector(".connect-how small")?.textContent ?? "")`));
    }
    await click('.guide-service[data-service="anthropic"]');
    const onTop = await s.js(`(() => { const r = document.querySelector(".connect-how button").getBoundingClientRect(); return !!document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest(".guide"); })()`);
    await s.shot("connect-2-help-open.png");
    await s.press("Escape", "Escape", 27);
    await sleep(150);
    const closed = await s.js(`({ guide: !!document.querySelector(".guide"), key: document.querySelector('.connect [data-field="key"]')?.value ?? null })`);
    check("help_shows_every_service_alike", onTop === true && help.open === 0 && !help.ringed && help.all.length === 11 && pages.slice(0, 9).every((x) => /^https:/.test(x)) && pages.slice(9).every((x) => x === "") && !closed.guide && closed.key === "sk-half", { help, pages, onTop, closed });
    await mode("local");
    await has(".connect-service");
    await click('.connect-service[data-way="here"]');
    await has('.connect [data-field="program"]');
    const here = [];
    for (const id of ["ollama", "lmstudio"]) {
      await choose(id, "program");
      here.push(await s.js(`({ address: document.querySelector('.connect [data-field="address"]').value, key: !!document.querySelector('.connect [data-field="key"]'), next: !document.querySelector(".connect button[type=submit]").disabled })`));
    }
    await s.shot("connect-2-here.png");
    check("this_computer_needs_no_key", here[0].address === "http://localhost:11434" && here[1].address === "http://localhost:1234/v1" && here.every((h) => !h.key && h.next), { here });
    await mode("api");
    await has('.connect [data-field="provider"]');
    await choose("other");
    await has('.connect [data-field="address"]');
    await type("address", api.address);
    await type("key", "sk-wrong");
    await click(".connect button[type=submit]");
    const wrong = await trouble();
    await s.shot("connect-3-wrong-key.png");
    const kept = await state();
    check("a_wrong_key_is_said_in_plain_words", /The key was not accepted/.test(wrong ?? "") && (kept.servers ?? []).length === 0, { wrong, servers: kept.servers?.length });
    await type("key", KEY);
    await click(".connect button[type=submit]");
    const listed = await has('.connect[data-stage="model"] .connect-model', 15000);
    const list = await s.js(`[...document.querySelectorAll(".connect-model span:first-of-type")].map((e) => e.textContent)`);
    check("the_models_come_from_the_service", listed === true && list.join() === "writer-broken,writer-large,text-embedding-one", { list });
    await model("writer-broken");
    await click(".connect button[type=submit]");
    const credit = await trouble();
    const before = await state();
    check("a_model_that_does_not_answer_is_not_used", /no credit left/.test(credit ?? "") && !before.now?.chat?.includes("/"), { credit, now: before.now });
    await model("writer-large");
    await s.shot("connect-4-model.png");
    await click(".connect button[type=submit]");
    const done = await has('.connect[data-stage="done"]', 15000);
    await s.shot("connect-5-done.png");
    const after = await state();
    const id = after.servers?.[0]?.id;
    const routes = Object.values(after.routes ?? {});
    check("the_setup_gives_all_work_to_the_service", done === true && after.runs === "local" && after.servers?.length === 1 && routes.length === 9 && routes.every((r) => r === `${id}/writer-large`) && !JSON.stringify(after).includes(KEY), { runs: after.runs, servers: after.servers?.length, routes });
    await click(".setup-skip");
    await s.until(`document.querySelector(".setup") ? null : true`, 5000);

    // Settings opens at the AI model, says what answers, and connects with the same steps.
    await s.key(",", { ctrl: true });
    await has(".settings");
    const now = await s.until(`document.querySelector('.settings-page:not([hidden]) .ai-card .ai-chat input:checked')?.closest(".ai-card").textContent ?? null`, 8000).catch(() => null);
    await s.shot("connect-6-settings.png");
    check("settings_say_what_answers", /writer-large/.test(now ?? ""), { now });
    await click("[data-add]");
    // Both pages in the five themes and a narrow window with large letters: nothing sticks out, all by keyboard.
    const spills = [];
    for (const [w, h] of [[1300, 900], [800, 500]]) {
      await s.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
      for (const theme of ["light", "dark", "sepia", "night", "contrast"]) {
        await s.js(`document.documentElement.dataset.theme = "${theme}"; document.documentElement.style.fontSize = "${w === 800 ? "150%" : ""}"`);
        for (const at of ["ways", "key"]) {
          if (at === "key") {
            await s.js(`document.querySelector('.connect-service[data-way="key"]').focus()`);
            for (const type of ["keyDown", "keyUp"]) await s.send("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, ...(type === "keyDown" ? { text: "\r" } : {}) });
            if (!(await has('.connect [data-field="provider"]', 3000)) || !(await choose("other"))) spills.push({ w, theme, bad: ["Enter did not open the page"] });
          }
          await sleep(150);
          const bad = await s.js(`(() => { const box = document.querySelector(".connect"), b = box.getBoundingClientRect(); return [...box.querySelectorAll("*")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > b.right + 1 || r.left < b.left - 1); }).slice(0, 3).map((e) => e.className || e.tagName); })()`);
          if (bad.length) spills.push({ w, theme, at, bad });
          await s.js(`document.querySelector(".connect").scrollIntoView({ block: "start" })`);
          await s.shot(`connect-${at}-${theme}-${w}.png`);
        }
        await click(".connect-actions button", "Back");
        await has(".connect-service");
      }
    }
    await s.send("Emulation.clearDeviceMetricsOverride", {});
    await s.js(`document.documentElement.style.fontSize = ""`);
    check("the_two_pages_fit_in_every_theme", spills.length === 0, { spills });
    const again = await toModels();
    await s.shot("connect-7-settings-model.png");
    const half = (await state()).servers?.length;
    await click('.settings-tab[data-page="assistant"]');
    await s.press("Escape", "Escape", 27);
    await s.until(`document.querySelector(".settings") ? null : true`, 5000);
    let left;
    for (let i = 0; i < 20 && (left = await state()).servers.length > 1; i++) await sleep(150);
    check("leaving_half_way_keeps_nothing", again === true && half === 2 && left.servers.length === 1 && left.runs === "local", { half, left: left.servers.length });

    // The guide lies over Settings, and Esc closes it alone.
    await s.key(",", { ctrl: true });
    await click('.settings-tab[data-page="llm"]');
    await click(".ai-head button", "Help");
    const guide = await has(".guide");
    await s.shot("connect-8-guide.png");
    await s.press("Escape", "Escape", 27);
    await sleep(200);
    const under = await s.js(`({ guide: !!document.querySelector(".guide"), settings: !!document.querySelector(".settings") })`);
    check("the_guide_closes_alone", guide === true && !under.guide && under.settings, under);

    // The other way: a model for this computer, without the rest of the setup.
    await click("[data-add]");
    await click('.connect-service[data-way="here"]');
    await has(".connect-download");
    await click(".connect-download button");
    const offer = await has('.setup-body[data-step="ai"] .setup-llm', 10000);
    const steps = await s.js(`document.querySelectorAll(".setup-step").length`);
    await s.shot("connect-9-download.png");
    check("a_model_is_downloaded_without_the_whole_setup", offer === true && steps === 2, { offer, steps });
    await click(".setup-skip");
  } finally {
    await s.close();
  }

  // ---- nothing connected: said before it is needed, with the way to connect ------------------------
  const empty = t.dir("no-models");
  mkdirSync(empty, { recursive: true });
  for (const k of ["EP_LLM_DIR", "EP_MODELS_DIR"]) delete process.env[k];
  process.env.EP_MODELS_DIR = empty;
  await t.phase("not_connected", async () => {
    const n = await t.launch({ args: [t.paper("arxiv-2111.12066v2.pdf")], data: t.dir("none"), webview: t.dir("none-webview") });
    const { click, toModels, model } = hands(n, api);
    const there = (sel, ms = 8000) => n.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false);
    const gone = (sel, ms = 8000) => n.until(`document.querySelector(${JSON.stringify(sel)}) ? null : true`, ms).catch(() => false);
    const press = (sel) => n.js(`document.querySelector(${JSON.stringify(sel)}).click()`);
    const card = (at) => n.js(`(() => { const e = document.querySelector(${JSON.stringify(`${at} .no-model`)}); if (!e) return null; const r = e.getBoundingClientRect(), b = e.querySelector("button").getBoundingClientRect(); return { says: e.innerText, icon: !!e.querySelector("svg"), fits: b.left >= r.left && b.right <= r.right && b.bottom <= r.bottom }; })()`);
    const good = (c) => !!c && /AI is not connected/.test(c.says) && /Connect AI/.test(c.says) && c.icon && c.fits;
    const page = () => there('.settings-page[data-page="llm"]:not([hidden]), .settings-tab[data-page="llm"][aria-selected="true"]');
    const leave = async () => (await n.press("Escape", "Escape", 27), gone(".settings"));

    await n.until(`document.querySelector(".pane.focused .text-layer span") ? true : null`, 20000);
    await n.key("a", { ctrl: true, shift: true });
    await there(".chat-panel .no-model");
    const chat = await card(".chat-panel");
    await n.shot("connect-none-chat.png");
    await press(".chat-panel .no-model button");
    const opened = await page();
    await n.shot("connect-none-settings.png");
    await leave();
    check("the_chat_says_it_is_not_connected", good(chat) && opened === true, { chat, opened });

    // The menu of a page has one row for it.
    const at = await n.js(`(() => { const b = document.querySelector(".pane.focused .scroller").getBoundingClientRect(); const e = [...document.querySelectorAll(".pane.focused .text-layer span")].find((x) => { const r = x.getBoundingClientRect(); return x.textContent.trim().length > 20 && r.top > b.top + 60 && r.bottom < b.bottom - 60; }); const r = e.getBoundingClientRect(); return { x: r.left + 20, y: r.top + r.height / 2 }; })()`);
    for (const type of ["mousePressed", "mouseReleased"]) await n.send("Input.dispatchMouseEvent", { type, ...at, button: "right", clickCount: 1 });
    await there(".ep-menu");
    const rows = await n.js(`[...document.querySelectorAll(".ep-menu .ep-menu-item")].map((e) => e.textContent.trim())`);
    await n.shot("connect-none-menu.png");
    await n.press("Escape", "Escape", 27);
    check("a_menu_offers_to_connect", rows[0]?.startsWith("Connect AI"), { rows });

    // The AI outline, in the narrow side panel.
    await click(".outline-switch [role=radio]", "AI outline");
    await there(".ai-outline .no-model");
    const outline = await card(".ai-outline");
    await n.shot("connect-none-outline.png");
    check("the_outline_says_it_is_not_connected", good(outline), { outline });

    // Asking the library.
    await n.press("L", "KeyL", 76, 10);
    await there(".ask .no-model");
    const ask = await card(".ask");
    await n.shot("connect-none-ask.png");
    check("asking_the_library_says_it_is_not_connected", good(ask), { ask });

    // Connected with the three steps: every sign goes by itself.
    await press(".ask .no-model button");
    await page();
    await click("[data-add]");
    const listed = await toModels();
    await model("writer-large");
    await click(".connect button[type=submit]");
    const answers = await there('.settings .connect-done', 20000);
    await leave();
    const left = await gone(".no-model", 10000);
    await n.shot("connect-none-connected.png");
    check("the_sign_goes_once_a_model_is_connected", listed === true && answers === true && left === true && (await n.js(`!!document.querySelector(".ask")`)), { listed, answers, left });
  });
  api.close();
});
