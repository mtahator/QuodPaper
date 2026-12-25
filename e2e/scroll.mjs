// How a paper feels under the hand, on the built app:
//
//   node e2e/scroll.mjs <reader.exe> <scratch-dir> [out-dir]
//
// In each paper colour: read on steadily, throw the page far down and up again, jump to another page and back.
// In every frame it looks at the pages in view: is anything drawn on them, is it the sharp drawing, and has it the
// colour of the paper. Then: how soon the page is sharp, and its words can be selected, once the hand rests.
// EP_SCROLL_PAPERS and EP_SCROLL_COLOURS (comma separated) choose others.

import { SCROLL } from "./lib/budgets.mjs";
import { watchCalls } from "./lib/calls.mjs";
import { sleep, suite } from "./lib.mjs";

const papers = process.env.EP_SCROLL_PAPERS?.split(",") ?? ["arxiv-2106.03711v2.pdf"];
const colours = process.env.EP_SCROLL_COLOURS?.split(",") ?? ["Original colours", "Sepia", "Night"];

/** In the page: `window.__scroll`, which moves the paper and writes down what each frame showed. */
const PROBE = `(() => {
  const sc = document.querySelector(".pane.focused .scroller");
  const frame = () => new Promise((r) => requestAnimationFrame(r));
  const inView = () => { const v = sc.getBoundingClientRect(); return [...sc.querySelectorAll(".page")].filter((p) => { const r = p.getBoundingClientRect(); return r.bottom > v.top + 1 && r.top < v.bottom - 1; }); };
  const there = (i) => !!i && i.complete && i.naturalWidth > 0;
  const seen = new Map();
  const look = () => {
    let state = "sharp";
    for (const p of inView()) {
      const [sharp, small] = [p.querySelector("img.page-canvas"), p.querySelector("img.page-preview")];
      const top = there(sharp) ? sharp : there(small) ? small : null;
      if (!top) { state = "blank"; continue; }
      const css = getComputedStyle(top);
      if (!seen.has(top.src)) seen.set(top.src, { blend: css.mixBlendMode, small: top === small, page: p.dataset.page });
      if (top === small || css.opacity !== "1") state = state === "blank" ? state : "soft";
    }
    return state;
  };
  const long = [];
  new PerformanceObserver((l) => l.getEntries().forEach((e) => long.push(Math.round(e.duration)))).observe({ type: "longtask", buffered: false });
  const until = async (test, ms = 6000) => { const t0 = performance.now(); while (performance.now() - t0 < ms) { if (test()) return Math.round(performance.now() - t0); await frame(); } return null; };
  const words = () => inView().every((p) => p.querySelectorAll(".text-layer span").length > 0);
  window.__scroll = {
    /** Move \`by\` px in each of \`n\` frames. */
    async move(by, n) {
      long.length = 0;
      const times = [], states = { sharp: 0, soft: 0, blank: 0 };
      let last = await frame();
      for (let i = 0; i < n; i++) {
        const before = sc.scrollTop;
        sc.scrollTop += by;
        if (sc.scrollTop === before) break;
        const now = await frame();
        times.push(now - last); last = now;
        states[look()]++;
      }
      const sharp_ms = await until(() => look() === "sharp");
      const words_ms = (sharp_ms ?? 0) + (await until(words) ?? 6000);
      await new Promise((r) => setTimeout(r, 400));
      const sorted = [...times].sort((a, b) => a - b);
      return { frames: times.length, ...states, late_frames: times.filter((t) => t > 25).length, p95_ms: Math.round(sorted[Math.floor(sorted.length * 0.95)] ?? 0), worst_ms: Math.round(sorted.at(-1) ?? 0), longest_task_ms: Math.max(0, ...long), sharp_ms, words_ms };
    },
    async jump(page) {
      const b = document.querySelector(".page-box");
      b.value = String(page);
      b.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await until(() => inView().some((p) => p.dataset.page === String(page)));
      const seen_ms = await until(() => look() !== "blank");
      return { page, seen_ms, sharp_ms: seen_ms + ((await until(() => look() === "sharp")) ?? 6000) };
    },
    /** The pictures seen whose paper has not the colour of the page: [how many were seen, the wrong ones]. */
    async wrong() {
      const rgb = (c) => { const x = document.createElement("canvas").getContext("2d"); x.fillStyle = c; x.fillRect(0, 0, 1, 1); return [...x.getImageData(0, 0, 1, 1).data].slice(0, 3); };
      const bg = rgb(getComputedStyle(document.documentElement).getPropertyValue("--page-bg").trim());
      const bad = [];
      for (const [src, how] of seen) {
        const bmp = await createImageBitmap(await (await fetch(src)).blob());
        const x = new OffscreenCanvas(1, 1).getContext("2d");
        x.drawImage(bmp, 1, 1, 1, 1, 0, 0, 1, 1);
        const d = [...x.getImageData(0, 0, 1, 1).data].slice(0, 3).map((v, i) => (how.blend === "multiply" ? (v * bg[i]) / 255 : v));
        if (d.some((v, i) => Math.abs(v - bg[i]) > 3)) bad.push({ ...how, colour: d.map(Math.round), paper: bg });
      }
      return { seen: seen.size, wrong: bad.length, first: bad[0] ?? null };
    },
  };
  return true;
})()`;

await suite("scroll", { outOptional: true }, async (t) => {
  const { check } = t;
  for (const paper of papers) for (const colour of colours) {
    const key = `${colour}, ${paper}`;
    await t.phase(key, async () => {
      const data = t.dir(key.replace(/\W+/g, "-"));
      const s = await t.launch({ args: [t.paper(paper)], data, webview: `${data}-web` });
      await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
      await s.theme(colour);
      await sleep(2500);
      const calls = await watchCalls(s);
      await s.js(PROBE);
      const r = {
        read_on: await s.js(`__scroll.move(40, 150)`),
        throw_down: await s.js(`__scroll.move(180, 45)`),
        throw_up: await s.js(`__scroll.move(-180, 60)`),
        read_back: await s.js(`__scroll.move(40, 60)`),
        jump: await s.js(`__scroll.jump(12)`),
        jump_back: await s.js(`__scroll.jump(2)`),
      };
      const drawn = (await calls.take()).filter((c) => c.command === "document.render" && c.ms !== null).map((c) => ({ ms: Math.round(c.ms), small: !!JSON.parse(c.input).background }));
      const ms = drawn.filter((d) => !d.small).map((d) => d.ms).sort((a, b) => a - b);
      r.draw = { pages: ms.length, middle_ms: ms[Math.floor(ms.length / 2)] ?? null, slowest_ms: ms.at(-1) ?? null };
      r.colour = await s.js(`__scroll.wrong()`);
      t.report[key] = r;
      const moves = [r.read_on, r.throw_down, r.throw_up, r.read_back];
      const seen = (names) => Object.fromEntries([["paper", key], ...names.map((n) => [n, moves.map((m) => m[n])])]);
      check("a_page_has_its_colour_from_its_first_picture", r.colour.seen > 0 && r.colour.wrong === 0, { paper: key, ...r.colour });
      check("no_page_is_blank_while_scrolling", moves.every((m) => m.frames > 0 && m.blank === 0), seen(["blank"]));
      check("no_long_task_while_scrolling", moves.every((m) => m.longest_task_ms <= SCROLL.longest_task_ms), seen(["longest_task_ms", "worst_ms", "late_frames"]));
      check("frames_come_in_time_while_scrolling", moves.every((m) => m.late_frames <= m.frames * SCROLL.late_share), seen(["frames", "late_frames", "p95_ms", "worst_ms"]));
      check("sharp_soon_after_the_scroll", moves.every((m) => m.sharp_ms !== null && m.sharp_ms <= SCROLL.sharp_ms), seen(["sharp_ms", "soft", "sharp"]));
      check("words_soon_after_the_scroll", moves.every((m) => m.words_ms <= SCROLL.words_ms), seen(["words_ms"]));
      check("a_page_seen_before_is_sharp_at_once", r.jump_back.sharp_ms <= SCROLL.again_ms, { paper: key, ...r.jump_back });
      await s.close();
    });
  }
});
