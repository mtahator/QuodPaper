// End-to-end check of equations that a model corrects (docs/design/plan-0.3.1.md, phase 2b): by
// itself behind the connections, after one yes, and never when the person said no.
//
//   EP_MODELS_DIR=<page models with egret-medium and latex-ocr> node e2e/enhance.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The picture model is a stand-in on this computer, so nothing leaves it.

import { existsSync, mkdirSync, symlinkSync } from "node:fs";
import { join, resolve } from "node:path";

import { sleep, suite } from "./lib.mjs";
import { readsRight, standInModel } from "./lib/model.mjs";

await suite("enhance", async (t) => {
  const { check, report } = t;
  const shared = process.env.EP_MODELS_DIR;
  if (!shared || !existsSync(join(shared, "latex-ocr"))) throw new Error("EP_MODELS_DIR needs the folder latex-ocr");
  process.env.EP_KEYSTORE = "memory";
  delete process.env.EP_LLM_DIR;
  const data = t.dir("enhance");
  const own = `${resolve(data)}-models`;
  mkdirSync(own, { recursive: true });
  if (!existsSync(join(own, "latex-ocr"))) symlinkSync(join(resolve(shared), "latex-ocr"), join(own, "latex-ocr"), "junction");

  const model = await standInModel({ answer: readsRight() });
  /** Questions with a picture. */
  const shown = () => model.asked.filter((a) => a.body?.messages?.some((m) => Array.isArray(m.content) && m.content.some((c) => c.type === "image_url")));
  const s = await t.launch({ args: [t.paper("arxiv-1909.13129v1.pdf")], data, webview: t.dir("enhance-webview") });
  const card = (state, ms = 30000) => s.until(`document.querySelector('.enhance-card[data-state="${state}"]')?.textContent ?? null`, ms).catch(() => null);
  const click = (sel, text = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`);
  const enhancing = () => s.call("connections.enhancing", null);
  const settles = async (fits, ms) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(500)) {
      const e = await enhancing();
      if (fits(e)) return e;
    }
    return enhancing();
  };
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 50 ? true : null`, 30000);
    const paper = (await s.call("workspace.list_papers", {}))[0];
    const from = Date.now();
    const profile = await s.call("connections.profile_paper", { paper: paper.id });
    report.profile = { proven: profile.proven, left_out: profile.left_out, ms: Date.now() - from };
    check("the_paper_has_equations_that_are_not_proven", profile.left_out > 0, report.profile);
    const none = await enhancing();
    check("without_a_model_nothing_is_asked", none.state === "none", { none });

    // ---- the question ----------------------------------------------------------------------------
    const server = await s.call("inference.add_server", { kind: "openai", name: "Stand-in", address: model.address });
    await s.call("inference.set_server_models", { id: server.id, models: ["stand-in"] });
    await s.call("inference.check_server_model", { id: server.id, model: "stand-in" });
    model.asked.length = 0;
    await s.call("inference.choose", { runs: "hybrid", routes: { equations: `${server.id}/stand-in` } });
    await s.call("connections.map", {});
    const open = await settles((e) => e.state === "ask", 30000);
    check("it_asks_once_with_the_number_and_the_tokens", open.state === "ask" && open.equations > 0 && open.equations <= 3 && open.papers === 1 && open.tokens === open.equations * 11200 && open.to_be_tried, { open });
    await sleep(4000);
    check("nothing_is_sent_before_the_yes", shown().length === 0, { asked: shown().length });

    await s.js(`document.querySelector('.topbar [aria-label^="Library"]').click()`);
    await s.until(`document.querySelector(".library-nav .nav-map") ? true : null`, 10000);
    await s.js(`document.querySelector(".library-nav .nav-map").click()`);
    const asks = await card("ask");
    await s.shot("enhance-1-ask.png");
    check("the_map_shows_the_question", /not proven/.test(asks ?? "") && /Nothing is sent|Pictures of them go to/.test(asks ?? "") && /made-up/.test(asks ?? ""), { asks });

    // ---- no, then yes ----------------------------------------------------------------------------
    await click(".enhance-card button", "Not now");
    const no = await settles((e) => e.state === "off", 15000);
    const gone = await s.until(`document.querySelector(".enhance-card") ? null : true`, 5000).catch(() => false);
    // The window may try a newly chosen model on the made-up equations; those are not the paper's.
    const ofPaper = (await s.call("document.known_equations", { file: paper.file })).equations.filter((k) => k.looked_by).length;
    check("not_now_sends_nothing", no.state === "off" && ofPaper === 0 && gone === true, { no, gone, ofPaper });
    await s.call("inference.choose", { enhance: true });
    const done = await settles((e) => e.state === "rests" && e.done > 0, 180000);
    await sleep(500);
    await s.shot("enhance-2-done.png");
    const known = (await s.call("document.known_equations", { file: paper.file })).equations;
    const looked = known.filter((k) => k.looked_by);
    check("after_the_yes_at_most_three_are_looked_at", done.done === open.equations && looked.length === open.equations, { done, looked: looked.map((k) => [k.object, k.mentions, k.check]) });
    const asked = shown().length;
    // The profile is made anew after the last look, so the map is asked once the window shows it.
    const says = await s.until(`(() => { const x = document.querySelector(".map-equations")?.textContent ?? ""; return x && !/ 0 read/.test(x) ? x : null; })()`, 30000).catch(() => null);
    const map = await s.call("connections.map", {});
    check("what_it_looked_at_is_used_and_never_called_proven", done.proven === 0 && map.proven === profile.proven && map.enhanced === looked.length && map.left_out === profile.left_out - looked.length && !!says, { proven: map.proven, enhanced: map.enhanced, left_out: map.left_out, says });
    await s.call("inference.choose", { enhance: true });
    await sleep(6000);
    check("an_equation_is_never_sent_twice", shown().length === asked, { asked: [asked, shown().length] });

    // ---- LaTeX by hand counts too, and apart -------------------------------------------------------
    const left = known.find((k) => k.read && k.check !== "sure" && !k.looked_by);
    const counts = async () => { const m = await s.call("connections.map", {}); return [m.proven, m.enhanced, m.edited, m.left_out, m.confirmed]; };
    const until = async (want) => { let now = []; for (let i = 0; i < 60 && `${now}` !== `${want}`; i++) { await sleep(500); now = await counts(); } return now; };
    const write = (latex) => s.call("document.edit_equation", { file: paper.file, object: { page: left.page, id: left.object }, latex });
    const was = await counts();
    const more = [was[0], was[1], 1, was[3] - 1, 0];
    await write("a_{n}+\\frac{b}{c}=0");
    const written = await until(more);
    const line = await s.until(`(() => { const x = document.querySelector(".map-equations")?.textContent ?? ""; return / 1 edited by you/.test(x) ? x : null; })()`, 30000).catch(() => null);
    await write("\\nothing{");
    const odd = await until(was);
    await write("a_{n}+\\frac{b}{c}=0");
    const again = await until(more);
    await write(null);
    const back = await until(was);
    check("what_a_person_wrote_is_used_until_it_is_taken_back", was[2] === 0 && `${written}` === `${more}` && !!line && `${odd}` === `${was}` && `${again}` === `${more}` && `${back}` === `${was}`, { was, written, line, odd, again, back });

    // The same for the app's own reading, once the person confirmed it.
    const drawn = known.find((k) => k.read && k.latex && k.check !== "sure" && !k.looked_by && !k.undrawn);
    const say = (latex) => s.call("document.confirm_equation", { file: paper.file, object: { page: drawn.page, id: drawn.object }, latex });
    const sure = [was[0], was[1], 0, was[3] - 1, 1];
    await say(drawn.latex);
    const confirmed = await until(sure);
    const says1 = await s.until(`(() => { const x = document.querySelector(".map-equations")?.textContent ?? ""; return / 1 confirmed by you/.test(x) ? x : null; })()`, 30000).catch(() => null);
    await say(null);
    const taken = await until(was);
    check("what_a_person_confirmed_is_used_until_the_tick_is_taken_off", `${confirmed}` === `${sure}` && !!says1 && `${taken}` === `${was}`, { was, confirmed, says1, taken });

    // ---- settings --------------------------------------------------------------------------------
    await s.key(",", { ctrl: true });
    await click('.settings-tab[data-page="llm"]');
    await s.js(`document.querySelector('.ai-more[data-more="runs"]').open = true`);
    const on = await s.until(`document.querySelector(".enhance-switch input")?.checked ?? null`, 10000).catch(() => null);
    await s.shot("enhance-3-settings.png");
    await s.js(`document.querySelector(".enhance-switch input").click()`);
    const off = await settles((e) => e.state === "off", 15000);
    check("the_switch_in_settings_turns_it_off", on === true && off.state === "off", { on, off: off.state });
  } finally {
    await s.close();
    model.close();
  }
});
