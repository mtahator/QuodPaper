// End-to-end check of connections (Stage E, design connections-2026-12-16 §16.9): two papers that
// share an equation (Laplace's, and steady heat conduction), no language model and no network.
//
//   node e2e/connections.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Find connections reads the library on this computer; the Connected panel then lists the other
// paper with its kind and the quotes on both sides; a quote of this paper goes to its page; the
// library map draws the folder and the selection; Discover opens without asking the network; the paper's methods are listed; Settings has the Knowledge packs page.
// Shots in Light and Dark.

import { sleep, suite } from "./lib.mjs";
import { replayOf } from "./lib/replay.mjs";
import { SPEED } from "./lib/budgets.mjs";

await suite("connections", async (t) => {
  const { check } = t;
  const bem = t.paper("arxiv-2401.11616v1.pdf");
  const heat = t.paper("arxiv-2609.35538v1.pdf");
  delete process.env.EP_LLM_DIR;
  let s = await t.launch({ args: [bem, heat] });
  const click = (sel, text) =>
    s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => ${text ? `x.textContent.includes(${JSON.stringify(text)})` : "true"}); e?.click(); return !!e; })()`);
  const theme = async (label) => {
    await s.theme(label);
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

    // The knowledge packs answer late: the related papers and methods are there without them.
    await s.js(`(() => {
      const real = window.fetch;
      window.__near = { real, asked: 0, answered: 0 };
      window.fetch = async function (to, options) {
        const b = options?.body;
        let asked = "";
        try { asked = JSON.parse(typeof b === "string" ? b : new TextDecoder().decode(b)).command; } catch {}
        if (asked !== "connections.pack_near") return real.apply(this, arguments);
        window.__near.asked += 1;
        await new Promise((r) => setTimeout(r, 4000));
        window.__near.answered += 1;
        return real.apply(this, arguments);
      };
    })()`);
    await s.js(`document.querySelector('.side.left [role="tab"]').click()`);
    await sleep(400);
    const related = await s.js(`(async () => {
      const t0 = performance.now();
      document.querySelector('.side.left [role="tab"][aria-label^="Connected"]').click();
      const there = () => document.querySelectorAll(".connected-list").length >= 2 && !!document.querySelector(".connected-list .connected-row");
      while (!there() && performance.now() - t0 < 10000) await new Promise((r) => requestAnimationFrame(r));
      return { there: there(), ms: Math.round(performance.now() - t0), asked: window.__near.asked, answered: window.__near.answered };
    })()`);
    await s.js(`window.fetch = window.__near.real`);
    check("related_papers_do_not_wait_for_packs", related.there && related.asked === 1 && related.answered === 0 && related.ms < 1000, related);

    // Discover opens on the paper, empty: nothing is asked of the network by itself.
    await click(".connected-actions button", "Discover");
    const intro = await s.until(`document.querySelector(".discover-dialog .map-empty")?.textContent ?? null`, 10000);
    await s.shot("connections-discover-light.png");
    check("discover_opens_and_asks_nothing", /cites|citing/i.test(intro ?? ""), { intro: intro?.slice(0, 80) });
    await click(".discover-dialog button", "Discover");
    const off = await s.until(`document.querySelector(".discover-dialog p.error")?.textContent ?? null`, 10000);
    check("discover_says_when_sources_are_off", /Sources/.test(off ?? ""), { off });
    await s.key("Escape");

    // The library map: the folder shown, then the papers selected.
    await s.js(`document.querySelector('.topbar [aria-label^="Library"]').click()`);
    await s.until(`document.querySelector(".library-nav .nav-map") ? true : null`, 10000);
    // The map's own call is held back, or made to fail, on its way out of the page.
    await s.js(`(() => {
      const real = window.fetch;
      window.__map = { wait: 0, fail: 0, empty: 0 };
      window.fetch = async function (to, options) {
        const b = options?.body;
        let asked = "";
        try { asked = JSON.parse(typeof b === "string" ? b : new TextDecoder().decode(b)).command; } catch {}
        if (asked !== "connections.map") return real.apply(this, arguments);
        if (window.__map.wait) await new Promise((r) => setTimeout(r, window.__map.wait));
        if (window.__map.fail) {
          window.__map.fail -= 1;
          return new Response(JSON.stringify({ code: "failed", kind: "connections.store", message: "The map could not be read" }), { headers: { "Tauri-Response": "error", "Content-Type": "application/json" } });
        }
        if (window.__map.answer) return new Response(JSON.stringify(window.__map.answer), { headers: { "Tauri-Response": "ok", "Content-Type": "application/json" } });
        return real.apply(this, arguments);
      };
    })()`);
    const summary = `(document.querySelector(".map-view .map-title .small")?.textContent ?? "")`;
    await s.js(`window.__map.wait = 1500`);
    const said = await s.js(`(async () => {
      const t0 = performance.now();
      document.querySelector(".library-nav .nav-map").click();
      while (!document.querySelector(".map-view .map-making") && performance.now() - t0 < 3000) await new Promise((r) => requestAnimationFrame(r));
      return { ms: Math.round(performance.now() - t0), text: document.querySelector(".map-view .map-making")?.textContent ?? null };
    })()`);
    const gone = await s.until(`/2 papers/.test(${summary}) && !document.querySelector(".map-view .map-making") ? true : null`, 15000);
    check("the_map_says_that_it_is_being_made", !!said?.text && said.ms < 100 && !!gone, { ...said, gone });

    // A paper comes in while the map is open: the old map stays until the new one is there.
    await s.js(`(() => {
      window.__map.empty = 0;
      window.__map.seen = 0;
      const look = () => {
        if (!window.__map.look) return;
        if (!document.querySelector(".map-view ul.sr-only li") || document.querySelector(".map-view .map-making")) window.__map.empty += 1;
        if (/Making it again/.test(${summary})) window.__map.seen += 1;
        requestAnimationFrame(look);
      };
      window.__map.look = true;
      look();
    })()`);
    await s.call("workspace.add_file", { path: t.paper("arxiv-2111.12066v2.pdf") });
    await s.call("connections.profile_library", { papers: null, force: false });
    const three = await s.until(`/3 papers/.test(${summary}) ? true : null`, 120000);
    const kept = await s.js(`(() => { window.__map.look = false; return { empty: window.__map.empty, seen: window.__map.seen }; })()`);
    check("the_old_map_stays_while_a_new_one_is_made", !!three && kept.empty === 0 && kept.seen > 0, { three, ...kept });

    // It cannot be made: the reason and a button, and the button makes it.
    await click(".library-nav .nav-item", "All papers");
    await s.js(`Object.assign(window.__map, { wait: 0, fail: 1 })`);
    await click(".library-nav .nav-map");
    const failed = await s.until(`document.querySelector(".map-view .map-failed")?.textContent ?? null`, 5000);
    await s.shot("connections-library-map-failed.png");
    await click(".map-view .map-failed button", "Try again");
    const mended = await s.until(`/3 papers/.test(${summary}) && !document.querySelector(".map-view .map-failed") ? true : null`, 15000);
    check("a_failed_map_can_be_tried_again", /could not be read/.test(failed ?? "") && !!mended, { failed, mended });
    // Three levels of topics (made up: three papers form none), the first named by a model: a level
    // is chosen with the keyboard, a topic is opened, and it says who named it.
    const real = await s.call("connections.map", {});
    const all = real.papers.map((_, i) => i);
    const group = (name, papers, more) => ({ name, hue: 210, papers, named_by: "title", ...more });
    const answer = {
      ...real,
      fields: [group("Heat in thin plates", all, { named_by: "model", about: "The papers solve for heat in plates." })],
      finer: [
        { name: "medium", fields: [group("Plates", all.slice(0, 2)), group("Rods", all.slice(2))] },
        { name: "detailed", fields: all.map((p, i) => group(`Part ${i + 1}`, [p])) },
      ],
    };
    await click(".library-nav .nav-item", "All papers");
    await s.js(`window.__map.answer = ${JSON.stringify(answer)}`);
    await click(".library-nav .nav-map");
    const levels = `[...document.querySelectorAll('.map-view [role="radiogroup"]')].find((g) => /finely/.test(g.getAttribute("aria-label") ?? ""))`;
    const offered = await s.until(`${levels} ? [...${levels}.querySelectorAll("button")].map((b) => b.textContent) : null`, 10000);
    check("the_map_offers_its_levels", JSON.stringify(offered) === JSON.stringify(["Broad", "Medium", "Detailed"]), { offered });
    const pane = `(document.querySelector(".map-view .map-pane")?.textContent ?? "")`;
    await s.js(`${levels}.querySelectorAll("button")[2].focus()`);
    await s.press("Enter", "Enter", 13, 0, "\r");
    const fine = await s.until(`/Part 1/.test(${pane}) && /Part 3/.test(${pane}) ? true : null`, 5000);
    await s.shot("connections-library-map-detailed.png");
    await click('.map-view [role="radiogroup"] button', "Broad");
    const broad = await s.until(`/Heat in thin plates/.test(${pane}) && !/Part 1/.test(${pane}) ? true : null`, 5000);
    check("a_level_is_chosen_with_the_keyboard", !!fine && !!broad, { fine, broad });
    await click(".map-view .map-pane button", "Heat in thin plates");
    const topic = await s.until(`/Named by a model/.test(${pane}) && /The papers solve for heat/.test(${pane}) && /Boundary Element/.test(${pane}) ? ${pane} : null`, 5000);
    await s.shot("connections-library-map-topic.png");
    check("a_topic_says_what_it_is_about_and_who_named_it", !!topic, { topic: topic?.slice(0, 160) });
    await s.js(`window.__map.answer = null`);
    // Two papers again, for what follows.
    const here = await s.call("workspace.list_papers", { limit: 10, offset: 0, query: null, collection: null, unfiled: false, tag: null, sort: "added" });
    const third = here.find((p) => /2111\.12066/.test(p.original_name ?? ""));
    await s.call("workspace.remove_paper", { id: third.id });
    await click(".library-nav .nav-item", "All papers");
    await click(".library-nav .nav-map");
    const count = await s.until(`(() => { const t = document.querySelector(".map-view .map-title .small")?.textContent ?? ""; return /2 papers · 1 connection/.test(t) ? t : null; })()`, 15000);
    await sleep(600);
    await s.shot("connections-library-map-light.png");
    check("library_map_places_both_papers_and_their_connection", !!count, { count });
    const legend = await s.js(`[...document.querySelectorAll(".map-view .map-legend-item")].map((x) => x.textContent)`);
    check("connections_are_coloured_by_kind_in_a_legend", legend.some((x) => /Same equation|Method applied|Same method/.test(x)), { legend });
    // Choose the paper: the pane beside the map lists its connections; choose one and the pane
    // asks the model why.
    const listed = await s.js(`document.querySelector(".map-view ul.sr-only")?.textContent ?? ""`);
    check("map_has_a_list_for_screen_readers", /Same equation|Method applied|Same method/.test(listed), { listed: listed.slice(0, 120) });
    await s.js(`(() => { const c = document.querySelector(".map-view .map-canvas"); c.focus(); c.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
    const box = await s.until(`document.querySelector(".map-view .map-pane .map-back") ? document.querySelector(".map-view .map-pane").textContent : null`, 5000);
    await s.shot("connections-library-map-box.png");
    check("a_paper_box_lists_its_connections", /Same equation|Method applied|Same method/.test(box ?? ""), { box: box?.slice(0, 120) });
    await s.js(`document.querySelector(".map-view .map-pane .map-edge-row .map-box-link")?.click()`);
    const why = await s.until(`(() => { const t = document.querySelector(".map-view .map-why")?.textContent ?? ""; return t && !/Explaining/.test(t) ? t : null; })()`, 20000);
    check("a_connection_box_explains_or_says_why_it_cannot", (why ?? "").length > 10, { why: why?.slice(0, 120) });
    // Back to the overview: the pane names the papers' topics, or says they form none.
    await s.js(`document.querySelector(".map-view .map-back")?.click()`);
    const overview = await s.until(`document.querySelector(".map-view .map-pane .map-hint") ? document.querySelector(".map-view .map-pane").textContent : null`, 5000);
    check("the_pane_gives_the_topics_when_nothing_is_chosen", /Topics/i.test(overview ?? ""), { overview: overview?.slice(0, 120) });

    await theme("Dark");
    await sleep(400);
    await s.shot("connections-library-map-dark.png");
    await theme("Light");

    // The papers selected: only they are drawn.
    await click(".library-nav .nav-item", "All papers");
    await s.until(`document.querySelectorAll(".paper-item .paper-check").length >= 2 || null`, 10000);
    await s.js(`document.querySelector(".paper-item .paper-check").click()`);
    await click(".library-selection button", "Map");
    const one = await s.until(`(() => { const t = document.querySelector(".map-view .map-title .small")?.textContent ?? ""; return /1 selected/i.test(t) && /1 papers? · 0 connections/.test(t) ? t : null; })()`, 15000);
    check("the_map_of_a_selection_has_only_those_papers", !!one, { one });
    // The map stays: after a restart of the window it is open again on the same papers.
    await s.js(`location.reload()`);
    await sleep(1500);
    await s.until(`document.querySelector(".library-view, .pane") ? true : null`, 30000);
    if (!(await s.js(`!!document.querySelector(".library-view")`))) await s.js(`document.querySelector('.topbar [aria-label^="Library"]').click()`);
    const again = await s.until(`(() => { const t = document.querySelector(".map-view .map-title .small")?.textContent ?? ""; return /1 selected/i.test(t) ? t : null; })()`, 15000);
    check("the_map_stays_after_a_restart", !!again, { again });
    await click(".library-nav .nav-item", "All papers");

    // A paper is removed: what is left on the map is named by titles, never by "?" or an id.
    await click('.library-tools [aria-label="List"]');
    await s.until(`document.querySelectorAll(".paper-item").length >= 2 || null`, 10000);
    const ids = (await s.call("workspace.list_papers", {})).map((p) => p.id);
    await s.js(`document.querySelector('.paper-item [aria-label="More for this paper"]').click()`);
    await click(".ep-menu-item", "Remove from library");
    await s.until(`document.querySelectorAll(".paper-item").length === 1 || null`, 8000);
    const [stays] = await s.call("workspace.list_papers", {});
    await click(".library-nav .nav-map");
    await s.until(`/1 paper/.test(document.querySelector(".map-view .map-title .small")?.textContent ?? "") && document.querySelector(".map-view ul.sr-only li") ? true : null`, 20000);
    const names = await s.js(`[...document.querySelectorAll(".map-view ul.sr-only li")].map((x) => x.textContent)`);
    const words = await s.js(`document.querySelector(".map-view").textContent`);
    await s.shot("connections-map-after-a-removal.png");
    check("no_paper_on_the_map_is_named_by_an_id", names.length === 1 && names[0].startsWith(stays.title ?? stays.original_name) && !names.some((x) => x.includes("?")) && !ids.some((id) => words.includes(id)), { names, stays: stays.title });

    // Started again, the map is read, not made: within the time of a kept map.
    const map = async () => {
      const t0 = performance.now();
      const m = await s.call("connections.map", { papers: null });
      return { ms: Math.round(performance.now() - t0), papers: m?.papers?.length ?? null, edges: m?.edges?.length ?? null };
    };
    const made = await map();
    await s.close();
    s = await t.launch({ args: [] });
    await s.until(`document.querySelector(".library-view, .pane, .topbar") ? true : null`, 30000);
    const read = await map();
    check("the_map_is_kept_over_a_restart", made.papers === 1 && read.papers === made.papers && read.edges === made.edges && read.ms < SPEED.kept_map, { made, read });

    await s.key(",", { ctrl: true });
    await s.until(`document.querySelector(".ep-dialog .settings") ? true : null`, 5000);
    await click('.settings-tab[data-page="packs"]');
    const packs = await s.until(`document.querySelector(".settings-page:not([hidden])")?.textContent ?? null`, 5000);
    await s.shot("connections-settings-packs.png");
    check("settings_has_knowledge_packs", /Knowledge packs/.test(packs ?? "") && /Add pack from folder/.test(packs ?? ""), {});
    await s.key("Escape");
  } finally {
    await s.close();
  }

  // A walk over slow sources, stopped in the middle: what was found stays, and it can go on.
  await t.phase("discover stopped", async () => {
    process.env.EP_SCHOLAR_REPLAY = replayOf(t.dir("replay-slow"), [{ url: "https://*", status: 404, ms: 1000 }]);
    const w = await t.launch({ args: [bem], data: t.dir("data-stop"), webview: t.dir("webview-stop") });
    const press = (sel, text) =>
      w.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.trim() === ${JSON.stringify(text)}); e?.click(); return !!e; })()`);
    await w.until(`document.querySelector(".pane.focused img.page-canvas")`, 30000);
    await w.call("knowledge.set_network", { allowed: true, air_gapped: false });
    await w.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
    await w.until(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]') ? true : null`, 4000);
    await w.js(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]').click()`);
    await w.until(`[...document.querySelectorAll(".connected-actions button")].some((b) => b.textContent.trim() === "Discover") || null`, 10000);
    await press(".connected-actions button", "Discover");
    await w.until(`document.querySelector(".discover-dialog .map-empty") ? true : null`, 10000);
    await press(".discover-dialog .discover-walk button", "Discover");
    const first = await w.until(`document.querySelectorAll(".discover-coming li").length || null`, 60000);
    await press(".discover-dialog .discover-walk button", "Stop");
    const said = await w.until(`document.querySelector('.discover-coming [role="status"]')?.textContent ?? null`, 5000).catch(() => null);
    const stays = await w.js(`document.querySelectorAll(".discover-coming li").length`);
    await w.shot("connections-discover-stopped.png");
    const went = await press(".discover-coming button", "Go on");
    const again = await w.until(`[...document.querySelectorAll(".discover-walk button")].some((b) => b.textContent.trim() === "Stop") || null`, 5000).catch(() => null);
    check("stop_keeps_what_was_found", first > 0 && /Stopped/.test(said ?? "") && stays >= first && went && !!again, { first, said, stays, went, again });
  });
});
