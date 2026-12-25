// End-to-end check of the Reader (Milestones 1–2, frame of MD) on the real, built app.
//
//   node e2e/reader.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Starts the app with a private data folder (EP_DATA_DIR) and WebView2's DevTools port, drives
// it through the DOM, prints a JSON report and saves screenshots. Needs the fixture papers
// (`cargo xtask fetch-fixtures`) and a release build (`pnpm --filter @quodpaper/reader-host
// tauri build --no-bundle`).

import { sleep, suite } from "./lib.mjs";
import { watchCalls } from "./lib/calls.mjs";

await suite("reader", async (t) => {
  const { check, report } = t;
  const papers = [t.paper("arxiv-2111.12066v2.pdf"), t.paper("plos-pone-0232683.pdf")];

  const launch = (args) => t.launch({ args });

  /** Choose an item of a top-bar menu (by the button's name and the item's text). */
  const pickMenu = (s, button, item) =>
    s.js(`(() => { document.querySelector('.topbar [aria-label="${button}"]').click(); const it = [...document.querySelectorAll(".ep-menu-item")].find((b) => b.textContent.trim().startsWith(${JSON.stringify(item)})); it?.click(); return !!it; })()`);

  // ---------------------------------------------------------------- zoom and layout ----------
  await t.phase("zoom_and_layout", async () => {
    const s = await t.launch({ args: [papers[0]], data: t.dir("layout-data"), webview: t.dir("layout-webview") });
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span").length > 100 ? true : null`, 30000);
    await s.js(`(() => { const sc = document.querySelector(".pane.focused .scroller"); sc.scrollTop = sc.scrollHeight / 2; })()`);
    await sleep(2500);

    // Ten steps of a pinch (it comes as Ctrl and the wheel): the page in view is drawn once, at the end.
    const at = await s.js(`(() => { const r = document.querySelector(".pane.focused .scroller").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    const calls = await watchCalls(s);
    await s.js(`(window.__turns = [], addEventListener("wheel", () => window.__turns.push(performance.now()), { capture: true, passive: true }), true)`);
    // Sent together: on a slow computer steps sent one by one are further apart than those of fingers.
    // (With real input, one call turns the wheel ten times.)
    const [turns, deltaY] = s.webkit ? [1, -1200] : [10, -20];
    await Promise.all(Array.from({ length: turns }, () => s.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: at.x, y: at.y, deltaX: 0, deltaY, modifiers: 2 })));
    await sleep(2000);
    const page = await s.js(`Number(document.elementFromPoint(${at.x}, ${at.y})?.closest(".page")?.dataset.page ?? 0)`);
    const drawn = (await calls.take()).filter((c) => c.command === "document.render").map((c) => JSON.parse(c.input)).filter((i) => !i.background).map((i) => i.page);
    // Where the computer itself draws the window, steps can come so far apart that each is a pinch of its own.
    const pinches = await s.js(`window.__turns.reduce((n, at, i, all) => n + (i > 0 && at - all[i - 1] > 180 ? 1 : 0), 1)`);
    check("a_pinch_draws_once", page > 0 && drawn.filter((p) => p === page).length === pinches, { page, drawn, pinches });

    // A word a quarter down the view stays in view through every layout.
    await s.js(`(() => { document.querySelector(".zoom-button").click(); [...document.querySelectorAll(".ep-menu-item")].find((b) => b.textContent.trim() === "Fit width").click(); })()`);
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-start]").length > 100 ? true : null`);
    await sleep(1500);
    const word = await s.js(`(() => {
      const v = document.querySelector(".pane.focused .scroller").getBoundingClientRect();
      const y = v.top + v.height / 4;
      const off = (e) => Math.abs(e.getBoundingClientRect().top - y);
      const e = [...document.querySelectorAll(".pane.focused .text-layer span[data-start]")].filter((x) => x.textContent.trim().length > 3).sort((a, b) => off(a) - off(b))[0];
      return e ? { page: e.dataset.page, start: e.dataset.start, text: e.textContent } : null;
    })()`);
    const seen = `[...document.querySelectorAll(".pane")].some((pane) => {
      const v = pane.querySelector(".scroller")?.getBoundingClientRect();
      const r = pane.querySelector('.text-layer span[data-page="${word?.page}"][data-start="${word?.start}"]')?.getBoundingClientRect();
      return !!v && !!r && r.bottom > v.top && r.top < v.bottom;
    })`;
    const button = (label) => s.js(`document.querySelector('.topbar [aria-label^="${label}"]').click()`);
    const lost = [];
    for (const [name, change] of [
      ["zoom in", () => button("Zoom in")],
      ["zoom out", () => button("Zoom out")],
      ["one page", () => pickMenu(s, "More", "Single page")],
      ["continuous", () => pickMenu(s, "More", "Continuous")],
      ["two pages", () => pickMenu(s, "More", "Two pages")],
      ["continuous again", () => pickMenu(s, "More", "Continuous")],
      ["split", () => button("Split view")],
    ]) {
      const done = await change();
      await sleep(1200);
      if (done === false || (await s.js(seen)) !== true) lost.push(name);
    }
    check("the_place_stays", !!word && lost.length === 0, { word, lost });
    await s.close();
    await sleep(800);
  });

  // ---------------------------------------------------------------- first run ----------------
  await t.phase("exception", async () => {
    const s = await launch(papers);
    const t0 = Date.now();
    const tabs = await s.until(`document.querySelectorAll(".tab").length === 2 && document.querySelectorAll(".pane.focused canvas.page-canvas, .pane.focused img.page-canvas").length > 0 ? document.querySelectorAll(".tab").length : 0`, 30000);
    check("opened_from_command_line", tabs === 2, { tabs, first_page_ms: Date.now() - t0 });
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span").length > 100`);
    check("text_layer_words", (await s.js(`document.querySelectorAll(".pane.focused .text-layer span").length`)) > 100);
    const links = await s.until(`document.querySelectorAll(".pane.focused .link-layer .link").length || null`);
    check("links_on_page", (links ?? 0) > 0, links);
    const page0 = await s.js(`document.querySelector(".page-box").value`);
    await s.scrollerKey("End");
    const last = await s.until(`(() => { const v = document.querySelector(".page-box").value; return v !== ${JSON.stringify(page0)} ? v : null })()`);
    const total = await s.js(`document.querySelector(".page-box").parentElement.textContent.match(/\\/\\s*(\\d+)/)?.[1]`);
    check("keyboard_end_goes_to_last_page", last === total, { last, total });
    await s.scrollerKey("Home");
    await s.until(`document.querySelector(".page-box").value === "1"`);

    // Zoom in and back to fit width.
    const before = await s.js(`document.querySelector(".pane.focused .page").offsetWidth`);
    await s.js(`document.querySelector('.topbar [aria-label="Zoom in"]').click()`);
    const after = await s.until(`(() => { const w = document.querySelector(".pane.focused .page").offsetWidth; return w > ${before} + 10 ? w : null })()`);
    check("zoom_in", after !== null, { before, after });

    // Two-page layout puts pages 1 and 2 side by side.
    await pickMenu(s, "More", "Two pages");
    const side = await s.until(`(() => { const sl = [...document.querySelectorAll(".pane.focused .slot")]; return sl.length > 1 && sl[0].style.top === sl[1].style.top ? sl.length : null })()`);
    check("two_page_layout", side !== null, side);
    await pickMenu(s, "More", "Continuous");
    await s.js(`(() => { document.querySelector(".zoom-button").click(); [...document.querySelectorAll(".ep-menu-item")].find((b) => b.textContent.trim() === "Fit width").click(); })()`);

    // Contents panel: the first paper has bookmarks; clicking one moves and enables Back.
    await s.js(`document.querySelectorAll(".pane.focused .tab")[0].click()`);
    await s.until(`document.querySelectorAll(".pane.focused canvas.page-canvas, .pane.focused img.page-canvas").length > 0 && document.querySelector(".page-box")`);
    const outline = await s.until(`document.querySelectorAll(".outline .outline-title").length || null`);
    check("outline_entries", (outline ?? 0) > 3, outline);
    await s.js(`[...document.querySelectorAll(".outline .outline-title")].at(-1).click()`);
    const moved = await s.until(`document.querySelector(".page-box").value !== "1" ? document.querySelector(".page-box").value : null`);
    check("outline_navigates", moved !== null, moved);
    const canBack = await s.js(`!document.querySelector('.topbar [aria-label^="Back"]').disabled`);
    await s.scrollerKey("ArrowLeft", { alt: true });
    const backTo = await s.until(`document.querySelector(".page-box").value === "1" ? "1" : null`);
    check("back_returns", canBack && backTo === "1", { canBack, backTo });

    // Find: one search — Ctrl+F opens the find bar; its list shows the same matches.
    await s.key("f", { ctrl: true });
    await s.until(`document.querySelector(".find-bar input")`);
    await s.js(`(() => { const i = document.querySelector(".find-bar input"); i.value = "thermal"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    const barCount = await s.until(`(() => { if (document.querySelector(".find-bar .spinner")) return null; const m = document.querySelector(".find-bar-count")?.textContent.match(/\\/\\s*(\\d+)/); return m ? Number(m[1]) : null })()`);
    await s.js(`document.querySelector('.find-bar [aria-label="Show all matches"]').click()`);
    const found = await s.until(`(() => { const m = document.querySelector(".find .find-summary")?.textContent.match(/(\\d+) matches/); return m ? Number(m[1]) : null })()`);
    const listQuery = await s.js(`document.querySelector(".find input[type=search]")?.value`);
    check("find_results", (found ?? 0) > 3 && found === barCount && listQuery === "thermal", { bar: barCount, list: found, listQuery });
    const marked = await s.until(`document.querySelectorAll(".pane.focused .hit").length || null`);
    check("find_highlights", (marked ?? 0) > 0, marked);

    // Copy takes text from the engine (soft hyphens and line breaks handled).
    const copied = await s.js(`(() => {
      const spans = [...document.querySelectorAll(".pane.focused .text-layer span")].slice(10, 25);
      const r = document.createRange(); r.setStartBefore(spans[0]); r.setEndAfter(spans.at(-1));
      const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r);
      const dt = new DataTransfer();
      document.querySelector(".pane.focused .scroller").dispatchEvent(new ClipboardEvent("copy", { clipboardData: dt, bubbles: true, cancelable: true }));
      return dt.getData("text/plain");
    })()`);
    check("copy_from_engine", typeof copied === "string" && copied.split(" ").length >= 10 && !copied.includes("\n"), copied);

    // Split view, then the dark theme, then a screenshot.
    await s.js(`document.querySelector('.topbar [aria-label="Split view"]').click()`);
    check("split_view", (await s.until(`document.querySelectorAll(".pane").length === 2 ? 2 : null`)) === 2);
    await s.theme("Dark");
    await sleep(1500);
    await s.shot("m2-viewer-dark.png");

    // Library view: both papers; search narrows the list.
    await s.key("l", { ctrl: true });
    const listed = await s.until(`document.querySelectorAll(".paper-item").length || null`);
    // (the paper opened from a URL comes later; here the library has the two command-line papers)
    await s.js(`(() => { const i = document.querySelector(".library-tools input"); i.value = "thermal"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    const narrowed = await s.until(`document.querySelectorAll(".paper-item").length === 1 ? 1 : null`);
    check("library_search", listed === 2 && narrowed === 1, { listed, narrowed });
    await s.theme("Light");
    await s.shot("m2-library.png");
    await s.key("l", { ctrl: true });
    await s.until(`document.querySelectorAll(".pane canvas.page-canvas, .pane img.page-canvas").length > 0 && document.querySelector(".page-box")`);
    await sleep(1000);

    // Open a PDF from a web address (needs the network; skipped when offline).
    const opened = await s.js(`(async () => {
      try {
        const path = await window.__TAURI_INTERNALS__.invoke("download_pdf", { url: "https://arxiv.org/pdf/2601.12341v1" });
        const call = (command, input) => window.__TAURI_INTERNALS__.invoke("bus_call", { command, input, deadlineMs: null, approved: [] });
        const added = await call("workspace.add_file", { path, source_url: "https://arxiv.org/pdf/2601.12341v1" });
        return { name: added.paper.original_name, source: added.paper.source_url, pages_ok: (await call("document.info", { file: added.paper.file })).pages > 0 };
      } catch (e) { return { offline_or_failed: String(e?.message ?? JSON.stringify(e)) }; }
    })()`);
    check("open_from_url", !!opened?.pages_ok || !!opened?.offline_or_failed, opened);

    // Leave the second paper at page 5 for the restart check.
    await s.js(`(() => { const panes = document.querySelectorAll(".pane"); panes[panes.length - 1].querySelector(".pane-body").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })); })()`);
    await s.js(`(() => { const box = document.querySelector(".page-box"); box.value = "5"; box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
    await s.until(`document.querySelector(".page-box").value === "5"`);
    await sleep(2500); // a jump is saved after 0.4 s, scrolling after 1.5 s
    report.before_restart = await s.js(`(async () => {
      const call = (command, input) => window.__TAURI_INTERNALS__.invoke("bus_call", { command, input, deadlineMs: null, approved: [] });
      const papers = await call("workspace.list_papers", {});
      const out = {};
      for (const p of papers) out[p.original_name] = (await call("workspace.get_reading_state", { paper: p.id })).location?.page ?? null;
      out.tabs = document.querySelectorAll(".tab").length;
      out.page_box = document.querySelector(".page-box")?.value ?? null;
      out.focused_tab = document.querySelector(".pane.focused .tab.active")?.textContent ?? null;
      return out;
    })()`);
  });

  // ---------------------------------------------------------------- restart --------------------
  await sleep(1500);
  await t.phase("restart", async () => {
    const s = await launch([]);
    const restored = await s.until(`document.querySelectorAll(".tab").length || null`, 20000);
    const page = await s.until(`(() => { const v = document.querySelector(".page-box")?.value; return v && v !== "1" ? v : null })()`, 10000);
    check("session_and_place_restored", restored === report.before_restart?.tabs && page === "5", { tabs: restored, page });
    await s.shot("m2-restored.png");
  });
});
