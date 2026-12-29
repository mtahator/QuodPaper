// End-to-end check of a connected service (docs/design/plan-0.3.1.md, phases 1 and 1b): it does
// everything, or what *Custom* says; its model is tried on made-up equations; a paper has a limit.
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
    await has(".settings-page:not([hidden]) .ai-now");
  };
  const unfold = () => s.js(`document.querySelector('.ai-more[data-more="runs"]').open = true`);
  /** The line about the model for equations, once it says one of these. */
  const fit = (which, ms = 90000) => s.until(`(() => { const e = document.querySelector(".runs-card .equation-model"); return ${JSON.stringify(which)}.includes(e?.dataset.fit) ? { fit: e.dataset.fit, says: e.querySelector("span[role=status]").textContent, links: e.querySelector(".equation-links")?.textContent ?? "" } : null; })()`, ms).catch(() => null);
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 25000);

    // ---- everything ------------------------------------------------------------------------------
    await open();
    await click(".ai-now button", "Connect a service");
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
    check("a_new_service_does_every_kind_of_work", now.runs === "api" && KINDS.every((k) => now.routes[k] === to), { runs: now.runs, routes: now.routes });
    await unfold();
    const good = await fit(["suitable", "mistakes", "slow", "fault"]);
    await s.shot("service-2-suitable.png");
    const pictures = model.asked.filter((a) => a.body.messages.some((m) => Array.isArray(m.content)));
    const kept = (await state()).servers[0].checks["stand-in"].equations;
    check("a_model_that_reads_right_is_suitable", good?.fit === "suitable" && kept?.fit === "suitable" && kept.right === 4 && kept.keeps_meaning && /^Good enough for connections/.test(good.links), { good, kept, requests: pictures.length });
    report.requests_of_the_check = pictures.length;

    // ---- wrong, broken, and slow -----------------------------------------------------------------
    const again = async (answer, which, ms) => {
      model.answer = answer;
      await click(".runs-card .equation-model button", "Check");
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

    // ---- custom ----------------------------------------------------------------------------------
    await s.js(`document.querySelector('.runs-option input[value="custom"]').click()`);
    await has(".runs-card .task-rows");
    const rows = await s.js(`[...document.querySelectorAll(".runs-card .task-row")].map((r) => ({ kind: r.dataset.kind, on: r.dataset.on, name: r.querySelector("strong").textContent, line: r.querySelector(".task-text .muted").textContent, uses: r.querySelector(".task-uses")?.textContent ?? "" }))`);
    check("custom_explains_every_kind_of_work", rows.length === KINDS.length && rows.every((r) => r.on === "true" && r.name && r.line.length > 20 && r.uses), { rows });
    await s.js(`document.querySelector('.runs-card .task-row[data-kind="notes"] input').click()`);
    const off = await s.until(`document.querySelector('.runs-card .task-row[data-kind="notes"][data-on="false"] .task-off')?.textContent ?? null`, 5000).catch(() => null);
    const custom = await state();
    check("what_is_switched_off_says_so_and_the_rest_stays", /^Off/.test(off ?? "") && custom.runs === "hybrid" && custom.routes.notes === "local" && KINDS.filter((k) => k !== "notes").every((k) => custom.routes[k] === to), { off, routes: custom.routes });

    // ---- the limit -------------------------------------------------------------------------------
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
          await has(".runs-card .task-rows");
          await sleep(300);
          const bad = await s.js(`(() => { const card = document.querySelector(".runs-card"), box = card.getBoundingClientRect(); return [...card.querySelectorAll("*")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > box.right + 1 || r.left < box.left - 1); }).slice(0, 3).map((e) => e.className || e.tagName); })()`);
          // Switches in one column, and rows no higher than their words.
          bad.push(...(await s.js(`(() => { const rows = [...document.querySelectorAll(".runs-card .task-row")], left = rows.map((r) => Math.round(r.querySelector("input").getBoundingClientRect().left)); const high = rows.filter((r) => [...r.children].reduce((n, c) => n + c.getBoundingClientRect().height, 0) + 24 + 8 * (r.children.length - 1) < r.getBoundingClientRect().height || r.querySelector(".task-what").getBoundingClientRect().height > r.querySelector(".task-text").scrollHeight + 12 || r.querySelector(".task-text").getBoundingClientRect().height > [...r.querySelector(".task-text").children].reduce((n, c) => n + c.getBoundingClientRect().height, 0) + 12); return [...(new Set(left).size > 1 ? ["switches: " + left] : []), ...high.map((r) => "high: " + r.dataset.kind)]; })()`)));
          if (bad.length) spills.push({ theme, w, size, bad });
          await s.js(`document.querySelector(".runs-card .task-rows").scrollIntoView({ block: "start" })`);
          await s.shot(`service-custom-${theme.toLowerCase()}-${w}-${size}.png`);
          await s.js(`document.querySelector(".runs-card .paper-limit").scrollIntoView({ block: "end" })`);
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
