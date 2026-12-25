// How long the app takes, and how often it asks for the same thing (docs/design/app-fix-plan-2026-12-25.md, §4).
//
//   node e2e/speed.mjs <reader.exe> <scratch-dir> <out-dir>
//
// On a made-up library of 20 papers, and the map of 150 (EP_SPEED_SMALL=1 leaves those out): the
// start, clicks in the library, a paper from an address, the Connected panel, the map, the matrix,
// highlights and the page layout. Each step gives its time (the middle of three) and the calls it
// made; `lib/budgets.mjs` says what they are held to. A quiet computer gives the numbers to compare.
// EP_MODELS_DIR (a folder with the page models) measures the start with them installed.

import { readFileSync } from "node:fs";
import { createServer } from "node:http";

import { sleep, suite } from "./lib.mjs";
import { SPEED, judgeSpeed, middle } from "./lib/budgets.mjs";
import { watchCalls } from "./lib/calls.mjs";
import { madeOf, standInModel } from "./lib/model.mjs";
import { madeUpPapers, madeUpPdf } from "./lib/papers.mjs";
import { openAlexWork, replayOf } from "./lib/replay.mjs";

await suite("speed", async (t) => {
  const { check, report } = t;
  delete process.env.EP_LLM_DIR;
  process.env.EP_KEYSTORE = "memory";
  process.env.EP_ZOTERO_PORT = "1";
  report.times = {};
  /** Keep a time and hold it to its budget. */
  const time = (name, ms, detail = {}) => {
    report.times[name] = ms;
    check(name, judgeSpeed(name, ms), { ms, budget: SPEED[name], ...detail });
  };

  /** Do something in the page and wait, frame by frame, until a condition holds; ms, or null. */
  const timed = (s, action, until, most = 60_000) =>
    s.js(`(async () => {
      const t0 = performance.now();
      ${action};
      while (performance.now() - t0 < ${most}) {
        if (${until}) return Math.round(performance.now() - t0);
        await new Promise((r) => requestAnimationFrame(r));
      }
      return null;
    })()`);
  const pick = (sel, text) => `[...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.textContent.includes(${JSON.stringify(text)}))`;
  /** Nothing was asked for half a second. */
  const quiet = async (watch, most = 60_000) => {
    const all = [];
    for (let end = Date.now() + most; Date.now() < end; ) {
      const now = await watch.take();
      all.push(...now);
      await sleep(500);
      if (now.length === 0 && all.length > 0) break;
    }
    return all;
  };
  const LIBRARY = `document.querySelector('.topbar [aria-label^="Library"]').click()`;
  const ready = (s) => s.until(`document.querySelector(".library-view .paper-item, .library-view .paper-cover, .library-view .folder-tile, .pane.focused") ? true : null`, 60_000);

  /** A library with `n` made-up papers, profiled when `connected`. */
  async function library(name, n, connected) {
    const data = t.dir(name);
    const s = await t.launch({ data, webview: t.dir(`${name}-webview`) });
    await s.until(`document.querySelector(".topbar") ? true : null`, 60_000);
    await s.until(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.current", input: null, deadlineMs: null, approved: [] })`, 60_000);
    const ids = [];
    for (const path of madeUpPapers(t.dir(`${name}-papers`), n)) {
      const p = await s.addPaper(path);
      if (!p?.id) throw new Error(`a paper was not added: ${JSON.stringify(p)}`);
      ids.push(p.id);
    }
    if (connected) await s.call("connections.profile_library", { papers: null, force: false });
    return { s, data, webview: t.dir(`${name}-webview`), ids };
  }

  const small = await library("speed-20", 20, true);
  await t.phase("start", async () => {
    // Folders, tags and highlights to look at.
    const s = small.s;
    const [a, b] = [await s.call("workspace.create_collection", { name: "First folder" }), await s.call("workspace.create_collection", { name: "Second folder" })];
    for (const [i, id] of small.ids.entries()) {
      await s.call("workspace.set_tags", { paper: id, tags: [i % 2 ? "odd" : "even"] });
      await s.call("workspace.add_to_collection", { collection: i % 2 ? a.id : b.id, papers: [id] });
      await s.call("document.annotations_apply", { paper: id, ops: [{ op: "add", annotation: { id: `mark-${i}`, page: 1, kind: "highlight", rect: { page: 1, x0: 72, y0: 100, x1: 200, y1: 112 }, quads: [], color: "#5fb236", opacity: 1, width: 1, body: `note ${i}`, text: "site", created_ms: 0, modified_ms: 0 } }] });
    }
    await s.close();
    await sleep(1500);
    const times = [];
    let first;
    for (let i = 0; i < 3; i++) {
      const t0 = Date.now();
      const s = await t.launch({ data: small.data, webview: small.webview, quickSetup: true });
      await ready(s);
      times.push(Date.now() - t0);
      if (i === 2) {
        // The page loads again with its calls watched from the first one.
        const watch = await watchCalls(s);
        await s.js(`location.reload()`);
        await sleep(300);
        await ready(s);
        first = await quiet(watch);
      }
      await s.close();
      await sleep(1200);
    }
    time("start", middle(times), { times, models: !!process.env.EP_MODELS_DIR });
    const asked = Object.entries(Object.groupBy(first, (c) => `${c.command} ${c.input}`)).filter(([, v]) => v.length > 1).map(([k, v]) => `${v.length} × ${k.slice(0, 120)}`);
    const early = first.filter((c) => /no_project_open|no_project/.test(c.failed ?? "")).map((c) => c.command);
    check("nothing_is_asked_before_a_library_is_open", early.length === 0 && asked.length === 0, { early, asked_twice: asked, calls: first.length });
  });

  await t.phase("small library", async () => {
    const s = await t.launch({ data: small.data, webview: small.webview, quickSetup: true });
    const watch = await watchCalls(s);
    await ready(s);
    if (!(await s.js(`!!document.querySelector(".library-view")`))) await s.js(LIBRARY);
    await s.until(`document.querySelector(".library-nav .nav-item") ? true : null`, 10_000);
    await quiet(watch);

    // Clicks in the library: a folder, a tag, the order.
    const titles = `[...document.querySelectorAll(".library-main .paper-title")].map((e) => e.textContent).join("|")`;
    const settled = `window.__calls.filter((c) => c.command === "workspace.list_papers").some((c) => c.ms !== null) && ${titles} !== window.__before`;
    const clicks = [];
    for (const [sel, text] of [[".library-nav .nav-item", "First folder"], [".library-nav .nav-item", "Second folder"], [".library-nav .nav-item", "First folder"]]) {
      await watch.take();
      clicks.push(await timed(s, `window.__before = ${titles}; ${pick(sel, text)}.click()`, settled, 5000));
      await quiet(watch);
    }
    time("library_clicks", middle(clicks), { clicks });

    // One paper from an address on this computer.
    const web = createServer((q, r) => {
      r.writeHead(200, { "content-type": "application/pdf" });
      r.end(madeUpPdf(500));
    });
    await new Promise((r) => web.listen(0, "127.0.0.1", r));
    await watch.take();
    await s.key("O", { ctrl: true, shift: true });
    await s.until(`document.querySelector(".ep-dialog .prompt-input") ? true : null`, 5000);
    await s.js(`(() => { const i = document.querySelector(".ep-dialog .prompt-input"); i.value = "http://127.0.0.1:${web.address().port}/paper.pdf"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    await s.js(`${pick(".ep-dialog .ep-dialog-actions button", "Download")}.click()`);
    const opened = await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 20_000);
    const lists = (await quiet(watch)).filter((c) => c.command === "workspace.list_papers");
    web.closeAllConnections();
    web.close();
    check("adding_from_the_web_reads_the_list_once", !!opened && lists.length <= 1, { opened, lists: lists.length });

    // The Connected panel of a paper, opened twice.
    const panel = [];
    const title = (await s.call("workspace.get_paper", { id: small.ids[3] })).title;
    await s.openFromLibrary(title).catch(() => {});
    await s.call("workspace.get_paper", { id: small.ids[3] });
    await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 20_000);
    await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
    await s.until(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]') ? true : null`, 5000);
    for (let i = 0; i < 2; i++) {
      await s.js(`document.querySelector('.side.left [role="tab"]').click()`);
      await sleep(400);
      panel.push(await timed(s, `document.querySelector('.side.left [role="tab"][aria-label^="Connected"]').click()`, `document.querySelector(".connected-list .connected-item, .connected .connected-actions")`, 20_000));
      await quiet(watch, 20_000);
    }
    time("connected_panel", panel[0]);
    time("connected_panel_again", panel[1]);

    // The page in view sharp again after a press of Zoom in (zooming out keeps the finer drawing).
    const zooms = [];
    const inView = `[...document.querySelectorAll(".pane.focused .page")].find((p) => p.getBoundingClientRect().bottom > innerHeight / 2)`;
    for (let i = 0; i < 3; i++) {
      await sleep(1200);
      zooms.push(await timed(s, `window.__wide = ${inView}.clientWidth; document.querySelector('.topbar [aria-label^="Zoom in"]').click()`,
        `(() => { const p = ${inView}; const i = p?.querySelector("img.page-canvas"); return i && p.clientWidth > window.__wide && i.complete && i.naturalWidth >= p.clientWidth * devicePixelRatio * 0.95; })()`, 5000));
    }
    time("layout_change", middle(zooms), { zooms });

    // The map, made anew and opened again.
    await s.js(LIBRARY);
    await s.until(`document.querySelector(".library-nav .nav-map") ? true : null`, 10_000);
    const openMap = async () => {
      await s.js(`${pick(".library-nav .nav-item", "All papers")}.click()`);
      await sleep(500);
      return timed(s, `document.querySelector(".library-nav .nav-map").click()`, `/\\d+ papers? · \\d+ connection/.test(document.querySelector(".map-view .map-title .small")?.textContent ?? "")`, 180_000);
    };
    time("map_first", await openMap());
    const again = await openMap();
    time("kept_map", again);
    // A change makes it anew.
    await s.call("workspace.remove_paper", { id: small.ids[0] });
    time("map_made_anew", await openMap());
    const said = await timed(s, `document.querySelector(".library-nav .nav-map").click()`, `document.querySelector(".map-view")`, 5000);
    report.times.map_seen = said;
    await s.call("workspace.restore_paper", { id: small.ids[0] });

    // All highlights: one call, not one for each paper.
    await quiet(watch, 5000);
    await s.js(`document.querySelector(".library-nav .nav-highlights").click()`);
    await s.until(`document.querySelectorAll(".highlights-view .highlight-row").length >= 20 ? true : null`, 20_000);
    const marks = (await quiet(watch)).filter((c) => /annotations/.test(c.command));
    check("highlights_of_the_library_are_one_call", marks.length === 1, { calls: marks.length });
    await s.close();
    await sleep(1000);
  });

  await t.phase("a model on a server", async () => {
    const cell = { status: "stated", value: "finite element method", quote: "We apply finite element method" };
    const model = await standInModel({ waits: 300, answer: ({ schema }) => (schema ? JSON.stringify(madeOf(schema, cell)) : "The study applies one method to its data [1].") });
    try {
      const s = await t.launch({ data: small.data, webview: small.webview, quickSetup: true });
      const watch = await watchCalls(s);
      await ready(s);
      await model.use(s);
      // The matrix of four papers, filled, then opened again.
      const cells = async () => {
        for (const paper of small.ids.slice(0, 4)) await s.call("knowledge.matrix_cell", { paper, column: { kind: "datasets" } });
      };
      await cells();
      const before = model.asked.length;
      const t0 = Date.now();
      await cells();
      time("matrix_again", Date.now() - t0, { asked_first: before, asked_again: model.asked.length - before });
      check("a_matrix_opened_again_asks_nothing", before > 0 && model.asked.length === before, { first: before, again: model.asked.length - before });

      // The chat is open and nobody touches the window: nothing is asked.
      await s.until(`document.querySelector(".topbar") ? true : null`, 5000);
      await s.js(LIBRARY);
      await s.until(`document.querySelector(".library-view .paper-open") ? true : null`, 8000);
      await s.js(`document.querySelector(".library-view .paper-open").click()`);
      await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 20_000);
      await s.key("a", { ctrl: true, shift: true });
      await s.until(`document.querySelector(".chat-panel .chat-ask textarea") ? true : null`, 5000);
      // Reading the paper for the first time goes on for a while.
      for (let i = 0; i < 60 && (await quiet(watch, 3000)).length > 0; i++);
      await sleep(5000);
      await watch.take();
      await sleep(30_000);
      const idle = await watch.take();
      // The time spent reading is kept every 15 s, and that is all.
      const reading = idle.filter((c) => c.command === "workspace.record_reading").length;
      check("a_quiet_window_asks_nothing", idle.length === reading && reading <= 3, { calls: watch.count(idle) });
      await s.close();
    } finally {
      model.close();
    }
  });

  // Discover, with sources that take a second for each answer; three of four works the paper cites
  // are in the list one source gives, the others are looked up one by one.
  await t.phase("discover", async () => {
    const paper = t.paper("arxiv-2111.12066v2.pdf");
    const dirs = { data: t.dir("discover"), webview: t.dir("discover-webview") };
    let s = await t.launch({ args: [paper], ...dirs });
    await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
    // The title is read after the first page shows; the sources are asked for the paper by it.
    const added = await s.until(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.list_papers", input: {}, deadlineMs: null, approved: [] }).then((l) => (l[0]?.title ? l[0] : null))`, 20_000);
    const entries = await s.call("knowledge.references", { paper: added.id });
    const cited = entries.map((e) => e.work).filter((w, n) => w?.title && n % 4 !== 3);
    await s.close();
    await sleep(1000);
    const slow = (url, body) => ({ url, body, ms: 1000, status: body ? 200 : 404 });
    const own = {
      ...openAlexWork(0, added.title),
      ...(added.authors?.length ? { authorships: added.authors.map((name) => ({ author: { display_name: name } })) } : {}),
    };
    const api = "https://api.openalex.org/works";
    const was = process.env.EP_SCHOLAR_REPLAY;
    process.env.EP_SCHOLAR_REPLAY = replayOf(t.dir("replay-discover"), [
      slow("https://*"),
      slow(`${api}/doi:*`, own),
      slow(`${api}/W*`, own),
      slow(`${api}?filter=title.search:*`, { results: [own] }),
      slow(`${api}?filter=cited_by:*`, { results: cited.map((w, n) => ({
        // By its own authors and year, or it is rightly taken for another work.
        ...openAlexWork(n + 1, w.title),
        ...(w.year ? { publication_year: w.year } : {}),
        ...(w.authors?.length ? { authorships: w.authors.map((name) => ({ author: { display_name: name } })) } : {}),
      })) }),
      slow(`${api}?filter=cites:*`, { results: Array.from({ length: 10 }, (_, n) => openAlexWork(n + 500, `A later study, number ${n + 1}`)) }),
    ]);
    try {
      s = await t.launch({ args: [paper], ...dirs, quickSetup: true });
      await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
      await s.call("knowledge.set_network", { allowed: true, air_gapped: false });
      await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
      await s.until(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]') ? true : null`, 4000);
      await s.js(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]').click()`);
      await s.until(`${pick(".connected-actions button", "Discover")} ? true : null`, 10_000);
      await s.js(`${pick(".connected-actions button", "Discover")}.click()`);
      await s.until(`document.querySelector(".discover-dialog .map-empty") ? true : null`, 10_000);
      const t0 = Date.now();
      const first = await timed(s, `${pick(".discover-walk button", "Discover")}.click()`, `document.querySelector(".discover-coming li")`, 120_000);
      const works = await s.js(`document.querySelectorAll(".discover-coming li").length`);
      const done = await s.until(`document.querySelector(".discover-stage .map-legend") ? true : null`, 180_000).catch(() => null);
      time("discover_first_work", first, { works, entries: entries.length, in_the_list: cited.length });
      time("discover", done ? Date.now() - t0 : null, { asked: (await s.call("knowledge.network_log", { limit: 500 }))?.length });
      await s.close();
    } finally {
      if (was === undefined) delete process.env.EP_SCHOLAR_REPLAY;
      else process.env.EP_SCHOLAR_REPLAY = was;
    }
  });

  if (!process.env.EP_SPEED_SMALL) {
    await t.phase("large library", async () => {
      const { s } = await library("speed-150", 150, true);
      // No paper is open: the library is on the screen already, and its button would close it.
      if (!(await s.js(`!!document.querySelector(".library-nav .nav-map")`))) await s.js(LIBRARY);
      await s.until(`document.querySelector(".library-nav .nav-map") ? true : null`, 20_000);
      const open = `document.querySelector(".library-nav .nav-map").click()`;
      const shown = `/\\d+ papers? · \\d+ connection/.test(document.querySelector(".map-view .map-title .small")?.textContent ?? "")`;
      time("map_150_first", await timed(s, open, shown, 600_000));
      const seen = await s.js(`document.querySelector(".map-view .map-title .small")?.textContent`);
      report.map_150 = seen;
      await s.close();
    });
  }
  // Read so that a suite moved without its helpers fails here, not in the middle.
  readFileSync(t.file("e2e/lib/budgets.mjs"));
});
