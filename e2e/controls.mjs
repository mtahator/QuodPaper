// Controls the other suites do not press (docs/design/app-controls-after-fixes-2026-12-25.md): a
// library of hundreds of papers, *Move to* in a paper's menu, a page chip and *Copy as Markdown* of
// the matrix, a section in *Contents*, Discover with 3 levels and 20 works each, a server taken away,
// and a page model downloaded to the end and removed.
//
//   node e2e/controls.mjs <reader.exe> <scratch-dir> <out-dir>
//
// EP_CONTROLS_PAPERS: how many papers the library has (300). The download is a real one (network);
// EP_CONTROLS_OFFLINE=1 leaves it out.

import { sleep, suite } from "./lib.mjs";
import { madeOf, standInModel } from "./lib/model.mjs";
import { madeUpPapers } from "./lib/papers.mjs";
import { openAlexWork, replayOf } from "./lib/replay.mjs";

await suite("controls", async (t) => {
  const { check } = t;
  delete process.env.EP_LLM_DIR;
  process.env.EP_KEYSTORE = "memory";
  process.env.EP_ZOTERO_PORT = "1";
  const pick = (sel, text) => `[...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.textContent.includes(${JSON.stringify(text)}))`;
  /** Do something in the page and wait, frame by frame, until a condition holds; ms, or null. */
  const timed = (s, action, until, most = 30_000) =>
    s.js(`(async () => {
      const t0 = performance.now();
      ${action};
      while (performance.now() - t0 < ${most}) {
        if (${until}) return Math.round(performance.now() - t0);
        await new Promise((r) => requestAnimationFrame(r));
      }
      return null;
    })()`);
  const LIBRARY = `document.querySelector('.topbar [aria-label^="Library"]').click()`;
  const many = Number(process.env.EP_CONTROLS_PAPERS ?? 300);
  const dirs = { data: t.dir("controls"), webview: t.dir("controls-webview") };

  await t.phase("a library of hundreds of papers", async () => {
    let s = await t.launch(dirs);
    await s.until(`document.querySelector(".topbar") ? true : null`, 60_000);
    await s.until(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.current", input: null, deadlineMs: null, approved: [] })`, 60_000);
    const ids = [];
    for (const path of madeUpPapers(t.dir("controls-papers"), many)) ids.push((await s.addPaper(path))?.id);
    const folder = await s.call("workspace.create_collection", { name: "First folder" });
    await s.close();
    await sleep(1000);
    const t0 = Date.now();
    s = await t.launch({ ...dirs, quickSetup: true });
    if (!(await s.until(`document.querySelector(".library-view .paper-item, .library-view .paper-cover") ? true : null`, 10_000))) await s.js(LIBRARY);
    await s.until(`document.querySelector(".library-view .paper-item, .library-view .paper-cover") ? true : null`, 20_000);
    const start = Date.now() - t0;
    const listed = `[...document.querySelectorAll(".library-main .paper-title")].map((e) => e.textContent)`;
    const last = await s.js(`(async () => {
      const box = [...document.querySelectorAll(".library-main, .library-main *")].find((e) => e.scrollHeight > e.clientHeight + 50 && /auto|scroll/.test(getComputedStyle(e).overflowY));
      const slow = []; let was = performance.now();
      for (let i = 0; box && i < 40; i++) { box.scrollTop += box.scrollHeight / 40; await new Promise((r) => requestAnimationFrame(r)); slow.push(performance.now() - was); was = performance.now(); }
      if (box) box.scrollTop = 0;
      return { scrolls: !!box, longest_frame_ms: Math.round(Math.max(0, ...slow)) };
    })()`);
    const folderMs = await timed(s, `window.__n = ${listed}.length; ${pick(".library-nav .nav-item", "First folder")}.click()`, `${listed}.length === 0`, 5000);
    const backMs = await timed(s, `${pick(".library-nav .nav-item", "All papers")}.click()`, `${listed}.length > 0`, 10_000);
    await s.shot("controls-library.png");
    check("a_library_of_hundreds_is_quick", ids.length === many && ids.every(Boolean) && folderMs !== null && backMs !== null && folderMs < 500 && backMs < 500, { papers: many, start_ms: start, folder_ms: folderMs, all_papers_ms: backMs, ...last });

    // A paper's own menu: Move to, then a folder.
    const title = await s.js(`${listed}[0]`);
    await s.js(`document.querySelector('.library-main [aria-label="More for this paper"], .library-main .row-action, .library-main .cover-menu').click()`);
    await s.until(`${pick(".ep-menu .ep-menu-item", "Move to")} ? true : null`, 3000);
    await s.js(`${pick(".ep-menu .ep-menu-item", "Move to")}.click()`);
    await s.until(`${pick(".ep-menu .ep-menu-item", "First folder")} ? true : null`, 3000);
    const moved = await timed(s, `${pick(".ep-menu .ep-menu-item", "First folder")}.click()`, `/moved/i.test(document.querySelector(".ep-toast, .toast")?.textContent ?? "") || !document.querySelector(".ep-menu")`, 5000);
    await sleep(500);
    const inFolder = await s.call("workspace.list_papers", { collection: folder.id, limit: 5, offset: 0 });
    check("a_paper_moves_from_its_menu", inFolder?.length === 1, { ms: moved, title: title?.slice(0, 40), in_folder: inFolder?.length });
    await s.close();
    await sleep(1000);
  });

  await t.phase("the matrix", async () => {
    const cell = { status: "stated", value: "finite element method", quote: "We apply finite element method" };
    const model = await standInModel({ waits: 50, answer: ({ schema, user }) => {
      const at = /We apply [^.]{5,60}/.exec(user);
      const quote = at?.[0] ?? cell.quote;
      // The passage it stands in: the last number before it.
      const passage = Number([...user.slice(0, at?.index ?? 0).matchAll(/\[(\d+)\] \(page/g)].at(-1)?.[1] ?? 1);
      return schema ? JSON.stringify(madeOf(schema, { ...cell, passage, quote, value: quote.slice(9) })) : "One method [1].";
    } });
    try {
      let s = await t.launch({ ...dirs, quickSetup: true });
      await s.until(`document.querySelector(".topbar") ? true : null`, 20_000);
      const server = await model.use(s);
      // The window reads which models there are when it starts.
      await s.close();
      await sleep(1000);
      s = await t.launch({ ...dirs, quickSetup: true });
      await s.until(`document.querySelector(".topbar") ? true : null`, 20_000);
      if (!(await s.js(`!!document.querySelector(".library-view")`))) await s.js(LIBRARY);
      await s.until(`document.querySelectorAll(".paper-item .paper-check").length > 2 ? true : null`, 10_000);
      await s.js(`[...document.querySelectorAll(".paper-item .paper-check")].slice(0, 2).forEach((c) => c.click())`);
      await s.until(`${pick(".library-selection button", "Compare in a matrix")} ? true : null`, 5000);
      await s.js(`${pick(".library-selection button", "Compare in a matrix")}.click()`);
      await s.until(`document.querySelector(".matrix-page") ? true : null`, 5000);
      await s.js(`[...document.querySelectorAll(".matrix-columns label")].filter((l) => !/^Datasets/.test(l.textContent.trim()) && l.querySelector("input").checked).forEach((l) => l.querySelector("input").click())`);
      await s.js(`${pick(".matrix-head button", "Fill the matrix")}.click()`);
      await s.until(`/2 of 2 cells/.test(document.querySelector(".matrix-page [role=status]")?.textContent ?? "") ? true : null`, 60_000);
      await s.shot("controls-matrix.png");
      await s.js(`(() => { window.__copied = null; const c = navigator.clipboard; const real = c.writeText.bind(c); c.writeText = (x) => ((window.__copied = x), real(x).catch(() => {})); })()`);
      await s.js(`${pick(".matrix-head button", "Export")}.click()`);
      await s.until(`${pick(".ep-menu [role^=menuitem]", "Copy as Markdown")} ? true : null`, 3000);
      await s.js(`${pick(".ep-menu [role^=menuitem]", "Copy as Markdown")}.click()`);
      const toast = await s.until(`/copied/i.test(document.body.innerText) ? true : null`, 3000);
      const copied = await s.js(`window.__copied`);
      check("the_matrix_is_copied_as_markdown", toast === true && (copied === null || /^\|.*\|/.test(copied)), { toast, start: copied?.slice(0, 80) });
      const chips = await s.js(`document.querySelectorAll(".matrix-table td.matrix-cell button.loc-chip").length`);
      const opened = chips ? await timed(s, `document.querySelector(".matrix-table td.matrix-cell button.loc-chip").click()`, `!document.querySelector(".matrix-page") && document.querySelector(".pane.focused img.page-canvas, .pane.focused img.page-preview")`, 15_000) : null;
      check("a_page_chip_of_the_matrix_opens_the_page", chips > 0 && opened !== null, { chips, ms: opened });

      // The server is taken away, with its models.
      await s.key(",", { ctrl: true });
      await s.until(`document.querySelector('.settings-tab[data-page="llm"]') ? true : null`, 5000);
      await s.js(`document.querySelector('.settings-tab[data-page="llm"]').click()`);
      // The pencil of its only model, *Remove* and once more, to the question.
      const press = (sel) => s.until(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e || e.disabled) return null; e.click(); return true; })()`, 10_000);
      const pressed = [await press(".ai-card [data-edit]"), await press(".edit-actions .ep-button"), await press(".edit-ask .ep-button:last-of-type")];
      const away = pressed.every(Boolean) && (await s.until(`document.querySelector(".ai-card") ? null : true`, 5000));
      const left = await s.call("inference.server_models", { id: server });
      await s.shot("controls-server-removed.png");
      check("a_server_is_taken_away", away === true && (left === null || !!left?.error || left?.length === 0), { away, pressed, asked_after: JSON.stringify(left)?.slice(0, 120) });
      await s.close();
      await sleep(1000);
    } finally {
      model.close();
    }
  });

  await t.phase("contents and text", async () => {
    const s = await t.launch({ args: [t.paper("arxiv-2111.12066v2.pdf")], data: t.dir("controls-paper"), webview: t.dir("controls-paper-webview") });
    await s.until(`document.querySelector(".pane.focused img.page-canvas, .pane.focused img.page-preview") ? true : null`, 30_000);
    // A page further on: the first one has its words before the suite can look.
    const words = await timed(s, `document.querySelector(".pane.focused .scroller").scrollTop = 6000; 0`,
      `(() => { const box = document.querySelector(".pane.focused .scroller").getBoundingClientRect(); return [...document.querySelectorAll(".pane.focused .page")].some((p) => { const r = p.getBoundingClientRect(); return r.top < box.bottom - 200 && r.bottom > box.top + 200 && p.querySelectorAll(".text-layer span").length > 20; }); })()`, 10_000);
    check("text_can_be_selected_soon", words !== null && words < 1500, { after_a_jump_ms: words });
    await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
    await s.js(`document.querySelector('.side.left [role="tab"][aria-label^="Contents"]')?.click()`);
    await s.until(`document.querySelectorAll(".side.left .outline .outline-title").length > 3 ? true : null`, 60_000);
    const went = await s.js(`(async () => {
      const box = document.querySelector(".pane.focused .scroller"), rows = [...document.querySelectorAll(".side.left .outline .outline-title")], was = box.scrollTop, t0 = performance.now();
      const row = rows[Math.min(rows.length - 1, 4)];
      row.click();
      while (box.scrollTop === was && performance.now() - t0 < 3000) await new Promise((r) => requestAnimationFrame(r));
      return { rows: rows.length, moved: Math.round(box.scrollTop - was), ms: Math.round(performance.now() - t0) };
    })()`);
    check("a_section_in_contents_goes_there", went.moved !== 0 && went.ms < 500, went);
    await s.close();
    await sleep(1000);
  });

  await t.phase("discover, 3 levels and 20 each", async () => {
    const paper = t.paper("arxiv-2111.12066v2.pdf");
    const own = { data: t.dir("controls-paper"), webview: t.dir("controls-paper-webview") };
    let s = await t.launch({ args: [paper], ...own, quickSetup: true });
    const added = await s.until(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.list_papers", input: {}, deadlineMs: null, approved: [] }).then((l) => (l[0]?.title ? l[0] : null))`, 20_000);
    await s.close();
    await sleep(1000);
    const said = (url, body) => ({ url, body, ms: 200, status: body ? 200 : 404 });
    const me = { ...openAlexWork(0, added.title), ...(added.authors?.length ? { authorships: added.authors.map((name) => ({ author: { display_name: name } })) } : {}) };
    const api = "https://api.openalex.org/works";
    // Every work cites and is cited by works of its own: a tree, level by level.
    const answers = [said("https://*"), said(`${api}/doi:*`, me), said(`${api}?filter=title.search:*`, { results: [me] }), said(`${api}/W9000000*`, me)];
    const work = (n) => openAlexWork(n, `Study number ${n} of flames and walls`);
    let next = 1;
    for (let level = [0], depth = 0; depth < 3; depth++) {
      const below = [];
      for (const n of level.slice(0, 40)) {
        const [cited, citing] = [0, 1].map(() => Array.from({ length: 20 }, () => next++));
        for (const m of [...cited, ...citing]) answers.push(said(`${api}/W${9_000_000 + m}*`, work(m)));
        answers.push(said(`${api}?filter=cited_by:W${9_000_000 + n}*`, { results: cited.map(work) }), said(`${api}?filter=cites:W${9_000_000 + n}*`, { results: citing.map(work) }));
        below.push(...cited, ...citing);
      }
      level = below;
    }
    const was = process.env.EP_SCHOLAR_REPLAY;
    process.env.EP_SCHOLAR_REPLAY = replayOf(t.dir("replay-controls"), answers);
    try {
      s = await t.launch({ args: [paper], ...own, quickSetup: true });
      await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
      await s.call("knowledge.set_network", { allowed: true, air_gapped: false });
      await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
      await s.until(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]') ? true : null`, 4000);
      await s.js(`document.querySelector('.side.left [role="tab"][aria-label^="Connected"]').click()`);
      await s.until(`${pick(".connected-actions button", "Discover")} ? true : null`, 10_000);
      await s.js(`${pick(".connected-actions button", "Discover")}.click()`);
      await s.until(`document.querySelector('.discover-dialog [aria-label="Levels"]') ? true : null`, 10_000);
      await s.js(`document.querySelector('.discover-dialog [aria-label="Levels"] [aria-label="3"]').click(); document.querySelector('.discover-dialog [aria-label="Per work"] [aria-label="20"]').click()`);
      const t0 = Date.now();
      await s.js(`${pick(".discover-walk button", "Discover")}.click()`);
      const done = await s.until(`document.querySelector(".discover-stage .map-legend") ? true : null`, 600_000);
      await sleep(1500);
      await s.shot("controls-discover-3x20.png");
      const text = await s.js(`document.querySelector(".discover-walk")?.textContent ?? ""`);
      const frame = await s.js(`(async () => { let was = performance.now(), most = 0; for (let i = 0; i < 60; i++) { await new Promise((r) => requestAnimationFrame(r)); most = Math.max(most, performance.now() - was); was = performance.now(); } return Math.round(most); })()`);
      check("discover_goes_three_levels_deep", done === true && /\d+ works?/.test(text), { s: Math.round((Date.now() - t0) / 1000), says: text.slice(0, 200), longest_frame_ms: frame, error: await s.js(`document.querySelector(".discover-dialog p.error")?.textContent ?? null`) });
      await s.close();
    } finally {
      if (was === undefined) delete process.env.EP_SCHOLAR_REPLAY;
      else process.env.EP_SCHOLAR_REPLAY = was;
    }
  });

  if (!process.env.EP_CONTROLS_OFFLINE)
    await t.phase("a model downloaded to the end", async () => {
      const was = process.env.EP_MODELS_DIR;
      process.env.EP_MODELS_DIR = t.dir("controls-models");
      const s = await t.launch({ args: [t.document("product-manual.pdf")], data: t.dir("controls-download"), webview: t.dir("controls-download-webview") });
      const page = async () => {
        await s.key(",", { ctrl: true });
        await s.until(`document.querySelector(".settings-tab") ? true : null`, 5000);
        for (const p of await s.js(`[...document.querySelectorAll(".settings-tab")].map((e) => e.dataset.page)`)) {
          await s.js(`document.querySelector('.settings-tab[data-page="${p}"]').click()`);
          if (await s.until(`[...document.querySelectorAll(".settings-page:not([hidden]) .model-row button")].some((b) => /Download/.test(b.textContent)) ? true : null`, 1500)) return p;
        }
        return null;
      };
      const where = await page();
      const row = `[...document.querySelectorAll(".settings-page:not([hidden]) .model-row")].filter((r) => [...r.querySelectorAll("button")].some((b) => /Download/.test(b.textContent)))[0]`;
      const name = await s.js(`${row}?.querySelector("strong").textContent`);
      const mine = `[...document.querySelectorAll(".settings-page:not([hidden]) .model-row")].find((r) => r.querySelector("strong")?.textContent === ${JSON.stringify(name)})`;
      const t0 = Date.now();
      await s.js(`[...${row}.querySelectorAll("button")].find((b) => /Download/.test(b.textContent)).click()`);
      const there = await s.until(`[...(${mine}?.querySelectorAll("button") ?? [])].some((b) => /Remove|Delete/.test(b.textContent)) ? true : null`, 600_000);
      const took = Math.round((Date.now() - t0) / 1000);
      await s.shot("controls-model-downloaded.png");
      check("a_model_is_downloaded_to_the_end", there === true, { page: where, name, s: took });
      await s.js(`[...${mine}.querySelectorAll("button")].find((b) => /Remove|Delete/.test(b.textContent)).click()`);
      const again = await s.until(`[...(${mine}?.querySelectorAll("button") ?? [])].some((b) => /Download/.test(b.textContent)) ? true : null`, 10_000);
      check("a_downloaded_model_is_removed", again === true, { name });
      await s.close();
      if (was === undefined) delete process.env.EP_MODELS_DIR;
      else process.env.EP_MODELS_DIR = was;
    });
});
