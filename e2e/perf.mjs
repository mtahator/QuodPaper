// Viewer performance on the real, built app (P1.M2.VW.1–2 budgets).
//
//   node e2e/perf.mjs <reader.exe> <scratch-dir> [out-dir]
//
// For each paper: open it alone, scroll from top to bottom in steps of 80 % of the view (one
// step per animation frame, then a short pause every few steps so pages can draw), and record:
// - long main-thread tasks (budget: none over 100 ms while scrolling the heavy S1 paper),
// - frames slower than 1/30 s during the scroll (smoothness),
// - JavaScript heap and live canvas pixels at the end (memory budget: < 150 MB for 30 pages).
// The budgets judged are those of `lib/budgets.mjs`; a paper that could not be measured fails.
// EP_PERF_PAPERS and EP_PERF_THEMES (comma separated) choose others.

import { join } from "node:path";

import { judgePerf } from "./lib/budgets.mjs";
import { sleep, suite } from "./lib.mjs";

const papers = process.env.EP_PERF_PAPERS?.split(",") ?? ["arxiv-2511.21915v1.pdf", "arxiv-2106.03711v2.pdf", "plos-pone-0232683.pdf"];
const themes = process.env.EP_PERF_THEMES?.split(",") ?? ["light", "dark"];

await suite("perf", { outOptional: true }, async (t) => {
  const { check } = t;
  for (const theme of themes) for (const name of papers) {
    const key = `${theme} ${name}`;
    let result;
    await t.phase(
      key,
      async () => {
        const data = t.dir(`${theme}-${name}`);
        // The setup screen is left open until the first page is timed.
        const s = await t.launch({ args: [t.paper(name)], data, webview: join(data, "webview"), setup: true, browserArgs: "--enable-precise-memory-info" });
        const t0 = Date.now();
        let firstPage = null;
        for (let i = 0; i < 400 && firstPage === null; i++) {
          if ((await s.js(`document.querySelectorAll(".pane.focused canvas.page-canvas, .pane.focused img.page-canvas").length > 0`)) === true) firstPage = Date.now() - t0;
          else await sleep(25);
        }
        await s.skipSetup(true);
        // Pick the theme in the theme menu, as a user would, and let the pages redraw.
        await s.theme(theme);
        await sleep(2000);
        result = await s.js(`(async () => {
          const longTasks = [];
          const obs = new PerformanceObserver((l) => l.getEntries().forEach((e) => longTasks.push(Math.round(e.duration))));
          let observing = PerformanceObserver.supportedEntryTypes.includes("longtask");
          if (observing) obs.observe({ type: "longtask", buffered: false });
          const sc = document.querySelector(".pane.focused .scroller");
          const frames = [];
          let last = performance.now();
          const pages = Number(document.querySelector(".page-box").parentElement.textContent.match(/\\/\\s*(\\d+)/)[1]);
          // First, as a reader starts: steady fast scrolling from the top (about 2400 px/s, like a
          // quick wheel or trackpad flick): in each frame, count the visible pages with nothing drawn on them yet.
          const painted = (p) => [...p.querySelectorAll("img.page-canvas, img.page-preview")].some((i) => i.complete && i.naturalWidth > 0 && getComputedStyle(i).opacity !== "0") || !!p.querySelector("canvas.page-canvas");
          const blankNow = () => {
            const v = sc.getBoundingClientRect();
            return [...sc.querySelectorAll(".page")].filter((p) => { const r = p.getBoundingClientRect(); return r.bottom > v.top && r.top < v.bottom && !painted(p); }).length;
          };
          let flickFrames = 0, blankFrames = 0, blankPages = 0;
          const flickEnd = Math.min(sc.scrollHeight - sc.clientHeight, sc.clientHeight * 25);
          while (sc.scrollTop < flickEnd - 1 && flickFrames < 1500) {
            sc.scrollTop += 40;
            await new Promise((r) => requestAnimationFrame(r));
            const b = blankNow();
            flickFrames++; if (b > 0) { blankFrames++; blankPages += b; }
          }
          sc.scrollTop = 0;
          await new Promise((r) => setTimeout(r, 300));
          const started = performance.now();
          let steps = 0;
          while (sc.scrollTop + sc.clientHeight < sc.scrollHeight - 2) {
            sc.scrollTop += sc.clientHeight * 0.8;
            await new Promise((r) => requestAnimationFrame(r));
            const now = performance.now(); frames.push(now - last); last = now;
            if (++steps % 5 === 0) { await new Promise((r) => setTimeout(r, 120)); last = performance.now(); }
          }
          const scrollMs = performance.now() - started;
          await new Promise((r) => setTimeout(r, 1500));
          obs.disconnect();
          const canvases = [...document.querySelectorAll("canvas.page-canvas")];
          const images = document.querySelectorAll("img.page-canvas").length;
          const px = canvases.reduce((a, c) => a + c.width * c.height, 0);
          const slow = frames.filter((f) => f > 33.4).length;
          return {
            pages,
            scroll_steps: steps,
            scroll_ms: Math.round(scrollMs),
            frames_over_33ms: slow,
            flick_frames: flickFrames,
            flick_blank_frames: blankFrames,
            flick_blank_pct: Math.round((100 * blankFrames) / Math.max(1, flickFrames)),
            frame_p95_ms: Math.round([...frames].sort((a, b) => a - b)[Math.floor(frames.length * 0.95)] ?? 0),
            long_tasks: longTasks.length,
            // Null when the browser cannot tell: that is not the same as none.
            longest_task_ms: observing ? Math.max(0, ...longTasks) : null,
            mounted_pages: document.querySelectorAll(".pane.focused .page").length,
            drawn_by: images > 0 ? "pdfium" : canvases.length > 0 ? "pdf.js" : "nothing",
            canvas_megapixels: Math.round(px / 1e5) / 10,
            canvas_mb: Math.round((px * 4) / 1e6),
            js_heap_mb: performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1e6) : null,
          };
        })()`);
        result = { ...result, first_page_ms: firstPage };
        await s.close();
      },
      `${key}_error`,
    );
    t.report[key] = result ?? { error: t.report[`${key}_error`] ?? "not measured" };
    const v = judgePerf(result);
    const seen = { paper: key, first_page_ms: result?.first_page_ms, longest_task_ms: result?.longest_task_ms, memory_mb: v.memory_mb };
    check("every_paper_is_measured", v.measured, seen);
    check("first_page_within_budget", v.first_page, seen);
    check("no_long_task_while_scrolling", v.long_tasks, seen);
    check("memory_within_budget", v.memory, seen);
    await sleep(800);
  }
});
