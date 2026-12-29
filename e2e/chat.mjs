// End-to-end check of chatting with a paper (P1.M6.UI.1–3, design language §17.14).
//
//   node e2e/chat.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Without a model: a question in the chat ends in "not checked" with the passages found as
// page chips; a chip opens its page and marks the passage; the chat is kept, listed and renamed; a
// chat over all open papers keeps both.
// The composer (§17.18): Enter sends and Ctrl+Enter adds a line, swapped by Settings → Send with; it
// grows with its text; Web turns on (allowing the network) and off.
// Narrow (§17.19): the panel stops at 320 px, everything fits, and the ways to answer are a menu.
// The whole library is asked after a paper was removed: it answers from the papers that are left.
// With a model (EP_LLM_DIR names a folder with a known GGUF): the answer streams, cites page 2 with a
// chip, and Stop ends an answer that is kept as stopped; with Web on, the answer is formatted and
// cites the web in its own colour. Scholarly sources and Wikipedia are recorded replies throughout.

import { join } from "node:path";

import { madeOf, standInModel } from "./lib/model.mjs";
import { sleep, suite } from "./lib.mjs";

await suite("chat", async (t) => {
  const { check } = t;
  const paper = t.paper("arxiv-2111.12066v2.pdf");
  const other = t.paper("arxiv-2311.07440v2.pdf");
  const llm = process.env.EP_LLM_DIR;
  const QUESTION = "How much cost saving can MPC-based control give compared to rule-based control?";
  // Answered right by Qwen3-4B in the golden chat set (page 2).
  const ANSWERED = "Which architecture do the authors start from to learn control-oriented models of real systems?";

  async function open(name, files = [paper]) {
    const s = await t.launch({ args: files, data: t.dir(name), webview: t.dir(`${name}-webview`) });
    await s.until(`document.querySelector(".pane.focused img.page-canvas")`, 20000);
    return s;
  }
  const click = (s, sel, text) =>
    s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => ${text ? `x.textContent.trim().startsWith(${JSON.stringify(text)})` : "true"}); e?.click(); return !!e; })()`);
  /** Open the chat and wait until the paper is indexed. */
  async function assistant(s, n = 1) {
    await s.key("a", { ctrl: true, shift: true });
    const shown = await s.until(`document.querySelector(".chat-panel .chat-ask textarea") ? true : null`, 4000);
    const papers = await s.until(`(async () => { const l = await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "knowledge.index_status", input: { scope: null }, deadlineMs: null, approved: [] }); return l?.length >= ${n} && l.every((x) => x.passages > 5) ? l.map((x) => x.paper) : null; })()`, 90000);
    return { shown, papers };
  }
  async function ask(s, q) {
    // A question is taken only once the last one is done (Send, not Stop, in the composer).
    await s.until(`document.querySelector(".chat-ask .chat-send.stop") ? null : true`, 30000);
    await s.js(`document.querySelector(".chat-ask textarea").focus()`);
    await s.send("Input.insertText", { text: q });
    for (const type of ["rawKeyDown", "keyUp"]) await s.send("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
  }
  /** The answer of the last turn once it is done: status, words and chips. */
  const lastTurn = (s, ms) =>
    s.until(
      `(() => { if (document.querySelector(".chat-panel .spinner")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")].at(-1); return a ? { status: a.dataset.status, text: a.textContent, chips: [...a.querySelectorAll(".explain-evidence .loc-chip, p .loc-chip")].map((c) => c.textContent) } : null; })()`,
      ms,
    );

  /** A key with modifiers (2: Ctrl); `text` types it as well (a new line in a text box). */
  async function press(s, key, modifiers = 0, text) {
    const code = key === "Enter" ? { code: "Enter", windowsVirtualKeyCode: 13 } : { code: key, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) };
    await s.press(key, code.code, code.windowsVirtualKeyCode, modifiers, text);
  }
  /** Settings → Chat → Send with. */
  async function sendWith(s, value) {
    await s.key(",", { ctrl: true });
    await s.until(`document.querySelector(".ep-dialog .settings") ? true : null`, 5000);
    const set = await s.js(`(() => { const row = [...document.querySelectorAll(".ep-dialog .settings-row")].find((r) => r.textContent.startsWith("Send with")); const sel = row?.querySelector("select"); if (!sel) return false; sel.value = ${JSON.stringify(value)}; sel.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    await click(s, ".ep-dialog button", "Close");
    const closed = await s.until(`document.querySelector(".ep-dialog") ? null : true`, 3000);
    return set && closed === true;
  }
  /** The chat as small as it goes: pulled in, in a snapped window, and with large text. */
  async function narrow(s) {
    const window = (width) => s.send("Emulation.setDeviceMetricsOverride", { width, height: 800, deviceScaleFactor: 1, mobile: false });
    const look = () =>
      s.js(`(() => { const side = document.querySelector(".side.right"), body = side.querySelector(".ep-panel-body"), card = side.querySelector(".chat-ask").getBoundingClientRect();
        const seen = (q) => { const r = side.querySelector(q)?.getBoundingClientRect(); return !!r && r.width > 0 && r.left >= card.left && r.right <= card.right; };
        return { width: side.getBoundingClientRect().width, sideways: body.scrollWidth - body.clientWidth, row: seen(".chat-mode"), menu: seen(".chat-mode-pick"), all: [".chat-toggle.web", ".chat-model", ".chat-send"].every(seen) }; })()`);
    await window(1400);
    await sleep(300);
    const wide = await look();
    const at = await s.js(`(() => { const r = document.querySelector(".side.right").previousElementSibling.getBoundingClientRect(); return { x: r.left + r.width / 2, y: 400 }; })()`);
    for (const [type, x] of [["mousePressed", at.x], ["mouseMoved", at.x + 200], ["mouseMoved", at.x + 400], ["mouseReleased", at.x + 400]]) await s.send("Input.dispatchMouseEvent", { type, x, y: at.y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    await sleep(300);
    const pulled = await look();
    await s.shot("chat-narrow.png");
    const fits = (l) => l.width >= 320 && l.sideways <= 0 && l.menu && !l.row && l.all;
    // Each way is chosen from the menu, and the longest name fits too.
    const chosen = [];
    for (const [name, mode] of [["Understanding", "understanding"], ["Quick read", "quick_read"], ["Facts", "facts"]]) {
      await click(s, ".chat-mode-pick");
      await s.until(`document.querySelectorAll(".ep-menu .ep-menu-item").length === 3 || null`, 3000);
      if (mode === "quick_read") await s.shot("chat-narrow-menu.png");
      await click(s, ".ep-menu .ep-menu-item", name);
      await sleep(150);
      const now = await s.js(`({ kept: localStorage.getItem("ep.chat-mode"), shown: document.querySelector(".chat-mode-pick").textContent.trim(), cut: document.querySelector(".chat-mode-pick > span").scrollWidth - document.querySelector(".chat-mode-pick > span").clientWidth })`);
      chosen.push({ ...now, ok: now.kept === mode && now.shown === name && now.cut <= 0 && fits(await look()) });
    }
    await window(560);
    await sleep(300);
    // The contents keep their place when a window shrinks; the chat, asked for, takes it.
    if (!(await s.js(`!!document.querySelector(".side.right")`))) await s.key("a", { ctrl: true, shift: true });
    await s.until(`document.querySelector(".side.right .chat-ask") ? true : null`, 3000);
    await sleep(300);
    const snapped = await look();
    await s.shot("chat-snapped.png");
    await s.js(`document.documentElement.style.fontSize = "150%"`);
    await sleep(200);
    const large = await look();
    await s.shot("chat-snapped-large.png");
    await s.js(`document.documentElement.style.fontSize = "100%"; localStorage.setItem("ep.right-width", "380")`);
    await s.send("Emulation.clearDeviceMetricsOverride");
    check("a_narrow_chat_has_room_for_everything", wide.row && !wide.menu && pulled.width === 320 && [pulled, snapped, large].every(fits) && chosen.every((c) => c.ok), { wide, pulled, chosen, snapped, large });
  }
  const turns = (s) => s.js(`document.querySelectorAll(".chat-turns .chat-turn").length`);
  const box = (s) => s.js(`(() => { const t = document.querySelector(".chat-ask textarea"); return { value: t.value, height: t.getBoundingClientRect().height }; })()`);

  // Every scholarly source and Wikipedia answer from recorded replies: nothing reaches the network.
  process.env.EP_SCHOLAR_REPLAY = t.file("fixtures/replay/scholar");

  // ---- no model ---------------------------------------------------------------------------------
  delete process.env.EP_LLM_DIR;
  const pageModels = process.env.EP_MODELS_DIR;
  delete process.env.EP_MODELS_DIR;
  {
    const s = await open("chat-none", [other, paper]);
    try {
      const { shown, papers } = await assistant(s, 2);
      check("assistant_tab_opens_and_papers_are_indexed", shown === true && papers?.length === 2, { papers });
      await narrow(s);
      const t0 = Date.now();
      await ask(s, QUESTION);
      const turn = await lastTurn(s, 15000);
      await s.shot("chat-no-model.png");
      check("no_model_shows_the_passages_found", turn?.status === "unsupported" && turn.chips.length > 0 && /settings/i.test(turn.text), { turn, ms: Date.now() - t0 });
      // A chip opens its page and marks the passage.
      await click(s, ".chat-answer .explain-evidence .loc-chip");
      const marked = await s.until(`document.querySelectorAll(".pane.focused .hit").length > 0 ? document.querySelectorAll(".pane.focused .hit").length : null`, 5000);
      await s.shot("chat-cite-opened.png");
      check("a_chip_marks_its_passage", !!marked, { marked });
      // The chat is kept, listed and renamed.
      await click(s, '.chat-head [aria-label^="Chats"]');
      const listed = await s.until(`document.querySelectorAll(".chat-list .chat-row").length || null`, 3000);
      const kept = await s.call("knowledge.chats", { scope: null });
      check("chat_is_kept_and_listed", listed === 1 && kept?.length === 1 && kept[0].turns === 1 && kept[0].scope?.papers?.length === 1, { listed, kept });
      if (kept?.[0]) await s.call("knowledge.rename_chat", { id: kept[0].id, title: "Savings" });
      const renamed = await s.call("knowledge.chat", { id: kept?.[0]?.id });
      check("chat_is_renamed", renamed?.title === "Savings", { title: renamed?.title });
      // Several papers: a new chat over all open papers.
      await click(s, '.chat-head [aria-label^="Chats"]');
      await click(s, '.chat-head .chat-scope');
      await click(s, '.chat-about [role="menuitemradio"]', "All open papers");
      await ask(s, "Which methods are compared in these papers?");
      const several = await lastTurn(s, 15000);
      const all = await s.call("knowledge.chats", { scope: null });
      const wide = all?.find((c) => c.id !== kept?.[0]?.id);
      await s.shot("chat-several-papers.png");
      check("chat_over_several_papers", wide?.scope?.papers?.length === 2 && several?.chips.length > 0, { several, scope: wide?.scope });

      // The composer: Ctrl+Enter is a new line and the box grows; Enter sends.
      const n0 = await turns(s);
      await s.js(`document.querySelector(".chat-ask textarea").focus()`);
      const one = await box(s);
      await s.send("Input.insertText", { text: "first line" });
      await press(s, "Enter", 2);
      await s.send("Input.insertText", { text: "second line" });
      await sleep(100);
      const two = await box(s);
      const n1 = await turns(s);
      const look = await s.js(`(() => { const a = document.querySelector(".chat-ask"); const send = a.querySelector(".chat-send"); const r = a.getBoundingClientRect(); return { radius: getComputedStyle(a).borderRadius, send: send?.getAttribute("aria-label"), round: send ? getComputedStyle(send).borderRadius : "", tools: [...a.querySelectorAll(".chat-tools > button, .chat-tools .chat-toggle")].map((b) => b.getAttribute("aria-label") || b.textContent.trim()), inside: [...a.querySelectorAll(".chat-tools *")].every((e) => { const b = e.getBoundingClientRect(); return b.width === 0 || (b.left >= r.left - 0.5 && b.right <= r.right + 0.5); }) }; })()`);
      await s.shot("chat-composer.png");
      await press(s, "Enter");
      const n2 = await s.until(`document.querySelectorAll(".chat-turns .chat-turn").length > ${n1} ? document.querySelectorAll(".chat-turns .chat-turn").length : null`, 5000);
      await lastTurn(s, 15000);
      check("composer_ctrl_enter_new_line_enter_sends", two.value === "first line\nsecond line" && two.height > one.height && n1 === n0 && n2 === n0 + 1 && look.inside && look.send === "Send" && look.tools.includes("Web"),
        { one, two, n0, n1, n2, look },
      );

      // Settings → Send with Ctrl+Enter: Enter adds a line, Ctrl+Enter sends.
      const set = await sendWith(s, "ctrl-enter");
      const hint = await s.js(`document.querySelector(".chat-hint")?.textContent`);
      await s.js(`document.querySelector(".chat-ask textarea").focus()`);
      await s.send("Input.insertText", { text: "one" });
      await press(s, "Enter", 0, "\r");
      await s.send("Input.insertText", { text: "two" });
      await sleep(100);
      const swapped = await box(s);
      const m1 = await turns(s);
      await press(s, "Enter", 2);
      const m2 = await s.until(`document.querySelectorAll(".chat-turns .chat-turn").length > ${m1} ? document.querySelectorAll(".chat-turns .chat-turn").length : null`, 5000);
      await lastTurn(s, 15000);
      const back = await sendWith(s, "enter");
      check("send_key_follows_the_setting", set && back && /^Ctrl\+Enter to send/.test(hint ?? "") && swapped.value === "one\ntwo" && m2 === m1 + 1, { set, hint, swapped, m1, m2 });

      // Web: on allows the network and is shown pressed; off again.
      const netBefore = (await s.call("knowledge.network_setting", null))?.allowed;
      await click(s, ".chat-ask .chat-toggle.web");
      const on = await s.until(`document.querySelector(".chat-toggle.web")?.getAttribute("aria-pressed") === "true" ? true : null`, 3000);
      const netAfter = (await s.call("knowledge.network_setting", null))?.allowed;
      await s.shot("chat-web-on.png");
      await click(s, ".chat-ask .chat-toggle.web");
      const off = await s.until(`document.querySelector(".chat-toggle.web")?.getAttribute("aria-pressed") === "false" ? true : null`, 3000);
      check("web_toggle_allows_the_network_and_turns_off", netBefore === false && on && netAfter === true && off, { netBefore, on, netAfter, off });
      // Facts | Understanding (design §17.19): apart from Web, kept, and sent with the question.
      const modeOf = `[...document.querySelectorAll(".chat-mode-option")].map((b) => b.getAttribute("aria-checked"))`;
      const startMode = await s.js(modeOf);
      await click(s, '.chat-mode-option:nth-child(2)');
      const understood = await s.until(`(() => { const m = ${modeOf}; return m[1] === "true" && localStorage.getItem("ep.chat-mode") === "understanding" ? m : null; })()`, 3000);
      const webStill = await s.js(`document.querySelector(".chat-toggle.web")?.getAttribute("aria-pressed")`);
      await s.shot("chat-mode.png");
      await click(s, '.chat-mode-option:nth-child(1)');
      const facts = await s.until(`localStorage.getItem("ep.chat-mode") === "facts" ? true : null`, 3000);
      // Without the page models no table can be read: said under a question on a table, not under one
      // that only says "at the same time".
      const unread = `[...document.querySelectorAll(".chat-turn .chat-answer")].at(-1)?.textContent.includes("The tables could not be read")`;
      await ask(s, "Can the controller heat several buildings at the same time?");
      const everyday = await lastTurn(s, 15000);
      const quiet = await s.js(unread);
      await ask(s, "What is the error in Table 2?");
      const onTable = await lastTurn(s, 15000);
      const said = await s.js(unread);
      await s.shot("chat-tables-unread.png");
      check("unread_tables_are_said_only_for_a_question_on_them", !!everyday && quiet === false && !!onTable && said === true, { everyday, onTable });
      check("answer_mode_switch_apart_from_web_and_kept", startMode?.join() === "true,false,false" && !!understood && webStill === "false" && facts === true, { startMode, understood, webStill });
    } finally {
      await s.close();
    }
  }

  // ---- the whole library, after a paper was removed --------------------------------------------
  {
    process.env.EP_KEYSTORE = "memory";
    const model = await standInModel({ answer: ({ schema }) => (schema ? JSON.stringify(madeOf(schema)) : "The controller is learned from data of real systems [1].") });
    let s;
    try {
      s = await open("chat-removed", [other, paper]);
      await model.use(s);
      const { papers } = await assistant(s, 2);
      const here = await s.call("workspace.list_papers", {});
      const removed = here.find((p) => /2311\.07440/.test(p.original_name ?? ""));
      // Removed by its menu in the Library, as a person does it.
      await click(s, '.topbar [aria-label^="Library"]');
      await click(s, '.library-tools [aria-label="List"]');
      const row = `[...document.querySelectorAll(".paper-item")].find((r) => r.textContent.includes(${JSON.stringify((removed.title ?? removed.original_name).slice(0, 30))}))`;
      await s.until(`${row} ? true : null`, 8000);
      await s.js(`${row}.querySelector('[aria-label="More for this paper"]').click()`);
      await click(s, ".ep-menu-item", "Remove from library");
      const left = await s.until(`document.querySelectorAll(".paper-item").length === 1 ? true : null`, 8000);
      await s.js(`document.querySelector(".paper-item .paper-open").click()`);
      await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 20000);
      if (!(await s.js(`!!document.querySelector(".chat-panel .chat-ask textarea")`))) await s.key("a", { ctrl: true, shift: true });
      await s.until(`document.querySelector(".chat-panel .chat-ask textarea") ? true : null`, 5000);
      await click(s, ".chat-head .chat-scope");
      await click(s, '.chat-about [role="menuitemradio"]', "The whole library");
      await ask(s, QUESTION);
      const turn = await lastTurn(s, 30000);
      const error = await s.js(`document.querySelector(".chat-panel .error, .ep-banner")?.textContent ?? null`);
      const chat = (await s.call("knowledge.chats", { scope: null }))?.[0];
      const cited = (await s.call("knowledge.chat", { id: chat?.id }))?.turns.at(-1)?.cites.map((c) => c.paper) ?? [];
      await s.shot("chat-after-a-removal.png");
      check("asking_the_library_after_removing_a_paper", papers?.length === 2 && !!left && !!turn && turn.text.length > 20 && turn.chips.length > 0 && cited.length > 0 && !cited.includes(removed.id) && !error, { left, turn, cited: cited.length, error });
    } finally {
      await s?.close();
      model.close();
    }
  }

  if (pageModels) process.env.EP_MODELS_DIR = pageModels;

  // ---- with a model -----------------------------------------------------------------------------
  if (llm) {
    process.env.EP_LLM_DIR = llm;
    const s = await open("chat-model");
    try {
      const { papers } = await assistant(s);
      const t0 = Date.now();
      // What it does is listed while it answers, and the list goes with the answer.
      await s.js(`(() => { window.__steps = []; new MutationObserver(() => { const l = [...document.querySelectorAll(".chat-steps li")].map((x) => x.textContent); if (l.length) window.__steps = l; }).observe(document.querySelector(".chat-turns"), { childList: true, subtree: true, characterData: true }); })()`);
      await ask(s, ANSWERED);
      const streamed = await s.until(`document.querySelector(".chat-panel .spinner") && /\\w{3}/.test([...document.querySelectorAll(".chat-turn .chat-answer")].at(-1)?.textContent ?? "") ? true : null`, 120000);
      const turn = await lastTurn(s, 120000);
      const ms = Date.now() - t0;
      await s.shot("chat-answer.png");
      const steps = await s.js(`({ said: window.__steps, left: document.querySelectorAll(".chat-steps").length })`);
      check("steps_are_listed_while_it_answers", steps.left === 0 && new Set(steps.said).size === steps.said.length && ["Reading ", "Writing the answer from ", "Checking every number "].every((w) => steps.said.some((x) => x.startsWith(w))), steps);
      check("answer_cites_page_2", ["supported", "partly"].includes(turn?.status) && /physics[- ]informed|PINN/i.test(turn.text) && turn.chips.some((c) => /\b2\b/.test(c)), { streamed, turn, ms });
      // Stop.
      await ask(s, "Explain in detail how the physics informed network is trained and what its inputs are.");
      await s.until(`document.querySelector(".chat-panel .spinner") ? true : null`, 10000);
      await sleep(1500);
      await click(s, ".chat-ask .chat-send.stop");
      const stopped = await lastTurn(s, 10000);
      check("stop_keeps_the_answer_as_stopped", stopped?.status === "stopped", { stopped });
      const kept = await s.call("knowledge.chats", { scope: { papers } });
      check("both_turns_are_kept", kept?.[0]?.turns === 2, { kept });
      // The paper cannot answer; asked of outside sources, the answer is labelled (KNO.6).
      await ask(s, "Which quantum computer was used to train the networks?");
      const notSaid = await lastTurn(s, 120000);
      const before = (await s.call("knowledge.network_log", { limit: 50 }))?.length ?? 0;
      await click(s, ".chat-turn .chat-answer .link-button", "Ask outside sources");
      const outside = await s.until(`(() => { if (document.querySelector(".chat-panel .spinner")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")].at(-1); return a && a.dataset.status !== "cannot_answer" ? { status: a.dataset.status, label: a.querySelector(".chat-outside-label")?.textContent ?? "", sources: [...a.querySelectorAll(".chat-outside-sources li")].map((l) => l.textContent), text: a.textContent } : null; })()`, 120000);
      const asked = await s.call("knowledge.network_log", { limit: 50 });
      await s.shot("chat-outside.png");
      check("cannot_answer_then_outside_sources_labelled", notSaid?.status === "cannot_answer" && before === 0 && outside?.status === "outside" && /Outside the paper/.test(outside.label) && outside.sources.some((x) => /Quantum annealing/.test(x)) && asked?.some((e) => e.url.includes("search=quantum")), { notSaid: notSaid?.status, outside, asked: asked?.length });
      // Web on: the answer is formatted Markdown and cites the web in its own colour (§17.18).
      await click(s, ".chat-ask .chat-toggle.web");
      await ask(s, "What is a physics-informed neural network? Answer as a short list.");
      const webbed = await s.until(`(() => { if (document.querySelector(".chat-panel .spinner")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")].at(-1); if (!a) return null; const chip = a.querySelector(".web-chip"); const paper = a.querySelector(".loc-chip"); return { status: a.dataset.status, web: [...a.querySelectorAll(".web-chip")].map((c) => c.textContent), paper: !!paper, colours: chip && paper ? [getComputedStyle(chip).color, getComputedStyle(paper).color] : null, raw: /\\*\\*|^\\s*[-*] /m.test(a.querySelector(".rich-text")?.textContent ?? ""), list: !!a.querySelector(".rich-text li") }; })()`, 180000);
      const wiki = (await s.call("knowledge.network_log", { limit: 50 }))?.some((e) => e.url.includes("wikipedia.org") && e.url.includes("physics"));
      await s.shot("chat-web-answer.png");
      // Understanding answers what the paper never words as asked (founder report: "What was the goal?").
      await click(s, ".chat-ask .chat-toggle.web");
      await click(s, '.chat-mode-option:nth-child(2)');
      await ask(s, "What was the goal?");
      const goal = await s.until(`(() => { if (document.querySelector(".chat-panel .spinner")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")].at(-1); return a ? { status: a.dataset.status, label: a.querySelector(".chat-mode-label")?.textContent ?? null, text: a.textContent.slice(0, 300), chips: a.querySelectorAll(".loc-chip").length } : null; })()`, 180000);
      await s.shot("chat-understanding.png");
      // Quick read is a chat mode (founder request 2026-12-14): the answer comes in its parts, each
      // point with a page chip.
      await click(s, '.chat-mode-option:nth-child(3)');
      await ask(s, "How was the model trained?");
      const quick = await s.until(`(() => { if (document.querySelector(".chat-panel .spinner")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")].at(-1); return a ? { status: a.dataset.status, label: a.querySelector(".chat-mode-label")?.textContent ?? "", text: a.textContent.slice(0, 300), chips: a.querySelectorAll(".loc-chip").length } : null; })()`, 300000).catch(() => null);
      await s.shot("chat-quick-read.png");
      await click(s, '.chat-mode-option:nth-child(1)');
      // The model button: its name with a dot for where it runs; a click lists the models.
      await click(s, ".chat-ask .chat-model");
      const menu = await s.until(`(() => { const m = document.querySelector(".chat-models"); if (!m) return null; return { label: document.querySelector(".chat-model-name")?.textContent.trim(), run: document.querySelector(".chat-model .ep-run-dot")?.dataset.run, models: [...m.querySelectorAll('[role="menuitemradio"]')].map((b) => [b.querySelector(".chat-model-text span").textContent, b.getAttribute("aria-checked")]), settings: !![...m.querySelectorAll('[role="menuitem"]')].find((b) => /Choose models/.test(b.textContent)) }; })()`, 3000);
      await s.shot("chat-models.png");
      await click(s, ".chat-ask .chat-model");
      check("model_button_shows_where_it_runs_and_lists_models", menu?.label === menu?.models.find((m) => m[1] === "true")?.[0] && ["gpu", "part", "cpu"].includes(menu.run) && menu.models.length > 0 && menu.settings, { menu });
      check("quick_read_is_a_chat_mode", quick && /Quick read/.test(quick.label) && (quick.status === "cannot_answer" || (quick.status === "supported" && quick.chips > 0)), { quick });
      check("understanding_answers_what_was_the_goal", goal && goal.status !== "cannot_answer" && /understanding/i.test(goal.label ?? "") && goal.chips > 0, { goal });
      check("web_answer_formatted_and_cites_the_web_apart", wiki && ["supported", "partly", "outside"].includes(webbed?.status) && webbed.web.some((w) => /Wikipedia/.test(w)) && !webbed.raw && (!webbed.colours || webbed.colours[0] !== webbed.colours[1]),
        { wiki, webbed },
      );
    } finally {
      await s.close();
    }
  }
});
