// End-to-end check of selecting text (design language §9.10), with real mouse input.
//
//   node e2e/selection.mjs <reader.exe> <scratch-dir> <out-dir>

import { join } from "node:path";

import { settled, sleep, suite } from "./lib.mjs";

await suite("selection", async (t) => {
  const { check } = t;
  const papers = { paper: t.paper("arxiv-2111.12066v2.pdf"), manual: t.document("product-manual.pdf") };

  // In the page: the visible words of page `p` whose printed box and span are compared.
  const FIT = `(() => {
    const bad = []; let n = 0;
    for (const s of document.querySelectorAll(".pane.focused .text-layer span[data-page]")) {
      const w = window.__words[s.dataset.page]?.find((w) => w.start === Number(s.dataset.start));
      if (!w) continue;
      const page = s.closest(".page").getBoundingClientRect();
      const k = page.width / window.__sizes[s.dataset.page];
      const r = s.getBoundingClientRect();
      n++;
      const err = Math.max(Math.abs(r.left - page.left - w.rect.x0 * k), Math.abs(r.right - page.left - w.rect.x1 * k), Math.abs(r.height - (w.rect.y1 - w.rect.y0) * k));
      if (err > 1.5) bad.push(s.textContent + ":" + err.toFixed(1));
    }
    return { n, bad: bad.length, sample: bad.slice(0, 5) };
  })()`;

  for (const [name, path] of Object.entries(papers)) {
    const s = await t.launch({ args: [path], data: t.dir(`selection-${name}`), webview: t.dir(`selection-${name}-webview`) });
    const mouse = (type, x, y, n = 1) => s.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: n });
    try {
      await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 20000);
      const file = (await s.call("workspace.list_papers", { limit: 5, offset: 0, sort: "added" }))[0].file;
      const info = await s.call("document.info", { file });
      const text = await s.call("document.text", { file, page: 1 });
      await s.js(`window.__words = { 1: ${JSON.stringify(text.words)} }; window.__sizes = { 1: ${JSON.stringify(info.sizes?.[0]?.width ?? info.page_sizes?.[0]?.width ?? null)} }`);
      if (!(await s.js(`window.__sizes[1]`))) await s.js(`window.__sizes[1] = ${JSON.stringify(findWidth(info))}`);
      const fit = await s.js(FIT);
      check("words_fit_the_print", fit.n > 10 && fit.bad <= fit.n * 0.01, { [`${name}_fit`]: fit });

      // The pointer over the middle of a printed letter finds that letter (or a neighbour).
      const hit = await s.js(`(() => {
        const boxes = ${JSON.stringify(text.boxes)}; const chars = Array.from(${JSON.stringify(text.text)});
        const page = document.querySelector('.pane.focused .page[data-page="1"]').getBoundingClientRect();
        const k = page.width / window.__sizes[1]; let n = 0, good = 0;
        for (let i = 0; i < boxes.length; i++) {
          const b = boxes[i]; if (!b || !/[A-Za-z0-9]/.test(chars[i])) continue;
          const x = page.left + (b[0] + b[2]) / 2 * k, y = page.top + (b[1] + b[3]) / 2 * k;
          if (y < 130 || y > innerHeight - 60) continue;
          const r = document.caretRangeFromPoint(x, y);
          const span = r?.startContainer.parentElement?.closest("span[data-page]");
          n++;
          if (span && Math.abs(Number(span.dataset.start) + r.startOffset - i) <= 1) good++;
        }
        return { n, good };
      })()`);
      check("pointer_finds_the_letter", hit.n > 20 && hit.good >= hit.n * 0.97, { [`${name}_hits`]: hit });

      // Drag from the middle of one word to the middle of another on the same line.
      const line = text.lines.map((l) => ({ ...l, words: text.words.filter((w) => w.start >= l.start && w.end <= l.end && w.end - w.start >= 3) })).filter((l) => l.words.length >= 2).sort((a, b) => (b.rect.y1 - b.rect.y0) - (a.rect.y1 - a.rect.y0))[0];
      const [w1, w2] = [line.words[0], line.words[line.words.length - 1]];
      const at = await s.js(`(() => { const p = document.querySelector('.pane.focused .page[data-page="1"]').getBoundingClientRect(); return { l: p.left, t: p.top, k: p.width / window.__sizes[1] }; })()`);
      const pt = (i, f) => { const b = text.boxes[i]; return { x: at.l + (b[0] + (b[2] - b[0]) * f) * at.k, y: at.t + ((b[1] + b[3]) / 2) * at.k }; };
      const from = pt(w1.start, 0.15);
      const to = pt(w2.end - 2, 0.9);
      await mouse("mousePressed", from.x, from.y);
      for (let i = 1; i <= 8; i++) await mouse("mouseMoved", from.x + ((to.x - from.x) * i) / 8, from.y + ((to.y - from.y) * i) / 8);
      await mouse("mouseReleased", to.x, to.y);
      await sleep(250);
      const got = await s.js(`(() => {
        const rows = [...document.querySelectorAll(".pane.focused .selection-row")].map((r) => r.getBoundingClientRect()).map((r) => [r.left, r.top, r.right, r.bottom]);
        const dt = new DataTransfer(); const ev = new ClipboardEvent("copy", { clipboardData: dt, bubbles: true, cancelable: true });
        document.querySelector(".pane.focused .scroller").dispatchEvent(ev);
        return { rows, copied: dt.getData("text/plain") };
      })()`);
      await s.shot(`selection-${name}.png`);
      const chars = Array.from(text.text);
      const squash = (t) => t.replace(/\s+/g, " ").trim();
      // The characters under the band are the ones copied.
      const row = got.rows[0] ?? [0, 0, 0, 0];
      const under = chars.filter((c, i) => {
        const b = text.boxes[i];
        if (!b || i < line.start || i >= line.end || /\s/.test(c)) return false;
        const x = at.l + ((b[0] + b[2]) / 2) * at.k;
        return x > row[0] && x < row[2];
      }).join("");
      const wide = Math.abs(row[0] - from.x) < 12 * at.k && Math.abs(row[2] - to.x) < 12 * at.k;
      check("blue_is_what_is_copied", got.rows.length === 1 && wide && squash(got.copied).replace(/ /g, "") === under, { [`${name}_selection`]: { copied: got.copied, under, rows: got.rows.length, wide } });

      // The buttons of the bar above the selection copy it too, and say so. (The clipboard belongs to
      // the person: what the page would write is taken here instead.)
      if (name === "paper") {
        await s.js(`(() => {
          window.__copied = [];
          const c = navigator.clipboard;
          c.writeText = async (text) => void window.__copied.push(text);
          c.write = async (items) => void window.__copied.push(await (await items[0].getType("text/plain")).text());
          document.addEventListener("copy", (e) => { const text = e.clipboardData?.getData("text/plain"); if (text) window.__copied.push(text); });
        })()`);
        const said = {};
        for (const label of ["Copy", "Copy with the citation and page number"]) {
          await s.js(`(() => { window.__copied = []; document.querySelector(".ep-toast .ep-icon-button, .ep-toast button")?.click(); })()`);
          await s.until(`document.querySelector(".ep-toast") ? null : true`, 12000);
          // The bar goes once it copied; the end of a selection brings it back.
          await s.js(`document.querySelector(".selection-bar") || document.querySelector(".pane.focused .scroller").dispatchEvent(new MouseEvent("mouseup", { bubbles: true }))`);
          const there = await s.until(`document.querySelector('.selection-bar [aria-label="${label}"]') ? true : null`, 3000);
          await s.click(`document.querySelector('.selection-bar [aria-label="${label}"]')`);
          said[label] = { there, toast: await s.until(`document.querySelector(".ep-toast")?.textContent || null`, 4000), text: await s.js(`window.__copied.at(-1) ?? null`) };
        }
        const [plain, cited] = Object.values(said);
        check("copying_text_says_so", /copied/i.test(plain.toast ?? "") && /copied/i.test(cited.toast ?? "") && squash(plain.text ?? "") === squash(got.copied) && (cited.text ?? "").length > (plain.text ?? "").length, said);
      }

      // Scrolling (and a window that gets a little smaller) keeps the pages, and so what is selected.
      const before = await s.js(`(window.__page = document.querySelector('.pane.focused .page[data-page="1"]'), getSelection().toString())`);
      await s.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: from.x, y: from.y + 60, deltaX: 0, deltaY: 90 });
      await sleep(500);
      const moved = await s.js(`document.querySelector(".pane.focused .scroller").scrollTop`);
      const size = await s.js(`({ w: innerWidth, h: innerHeight })`);
      await s.send("Emulation.setDeviceMetricsOverride", { width: size.w - 60, height: size.h - 40, deviceScaleFactor: 0, mobile: false });
      await sleep(500);
      const kept = await s.js(`({ same: window.__page.isConnected, selected: getSelection().toString() })`);
      check("a_selection_survives_scrolling", moved > 20 && before.length > 3 && kept.same === true && kept.selected === before, { [`${name}_scrolled`]: { moved, before, ...kept } });
      await s.send("Emulation.clearDeviceMetricsOverride", {});
      await s.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: from.x, y: from.y + 60, deltaX: 0, deltaY: -400 });
      await sleep(500);

      // After zooming twice the words still fit (heights were once left behind).
      for (let i = 0; i < 2; i++) await s.js(`document.querySelector('.topbar [aria-label^="Zoom in"]').click()`);
      await sleep(900);
      const after = await s.js(FIT);
      const wider = await s.js(`document.querySelector('.pane.focused .page[data-page="1"]').getBoundingClientRect().width / window.__sizes[1]`);
      check("words_fit_after_zoom", wider > at.k * 1.05 && after.n > 5 && after.bad <= after.n * 0.01, { [`${name}_zoomed`]: { ...after, from: at.k, to: wider } });

      // Scroll fast, stop, and drag over words as soon as a page not seen before has them.
      if (name === "paper") {
        const middle = await s.js(`(() => { const r = document.querySelector(".pane.focused .scroller").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
        for (let i = 0; i < 12; i++) await s.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: middle.x, y: middle.y, deltaX: 0, deltaY: 600 });
        await settled(s, `document.querySelector(".pane.focused .scroller").scrollTop`);
        const stopped = Date.now();
        // Three words of one line near the middle of the view, and where a drag over them begins and ends.
        const words = await s.until(`(() => {
          const v = document.querySelector(".pane.focused .scroller").getBoundingClientRect();
          const all = [...document.querySelectorAll(".pane.focused .text-layer span[data-start]")].filter((e) => Number(e.dataset.page) > 1 && e.textContent.trim().length > 2);
          const box = (e) => e.getBoundingClientRect();
          for (let i = 0; i + 2 < all.length; i++) {
            const [a, b, c] = [box(all[i]), box(all[i + 1]), box(all[i + 2])];
            if (a.top < v.top + v.height * 0.3 || a.bottom > v.top + v.height * 0.8) continue;
            // The page is wider than the pane after the zoom: a line can begin outside it.
            if (a.left < v.left + 20 || c.right > v.right - 40) continue;
            if (Math.abs(a.top - b.top) > 2 || Math.abs(a.top - c.top) > 2 || !(a.right < b.left && b.right < c.left) || c.right - a.left > 400) continue;
            const between = Number(all[i + 2].dataset.start) - Number(all[i].dataset.start);
            if (between > all[i].textContent.length + all[i + 1].textContent.length + 4) continue;
            return { text: [all[i], all[i + 1], all[i + 2]].map((e) => e.textContent.trim()).join(" "), from: { x: a.left + 1, y: (a.top + a.bottom) / 2 }, to: { x: c.right - 1, y: (c.top + c.bottom) / 2 } };
          }
          return null;
        })()`, 5000);
        const waited = Date.now() - stopped;
        let copied = null;
        if (words) {
          await mouse("mousePressed", words.from.x, words.from.y);
          for (let i = 1; i <= 8; i++) await mouse("mouseMoved", words.from.x + ((words.to.x - words.from.x) * i) / 8, words.to.y);
          await mouse("mouseReleased", words.to.x, words.to.y);
          await sleep(250);
          copied = await s.js(`(() => { const dt = new DataTransfer(); document.querySelector(".pane.focused .scroller").dispatchEvent(new ClipboardEvent("copy", { clipboardData: dt, bubbles: true, cancelable: true })); return dt.getData("text/plain"); })()`);
        }
        check("text_can_be_selected_after_a_scroll", !!words && waited < 1500 && squash(copied ?? "") === squash(words.text), { scrolled: { waited, want: words?.text, copied } });
      }
    } finally {
      await s.close();
      await sleep(500);
    }
  }

  // A Persian paper: the engine gives the words in reading order (spike S2, finding 3), and a drag
  // from the right of a line leftwards copies them in that order (each word takes its own direction).
  {
    const path = t.file("fixtures/papers/fawiki-artificial-neural-network.pdf");
    const s = await t.launch({ args: [path], data: t.dir("selection-persian"), webview: t.dir("selection-persian-webview") });
    const mouse = (type, x, y) => s.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    try {
      await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 20000);
      const file = (await s.call("workspace.list_papers", { limit: 5, offset: 0, sort: "added" }))[0].file;
      const width = findWidth(await s.call("document.info", { file }));
      const text = await s.call("document.text", { file, page: 1 });
      const chars = Array.from(text.text);
      // Its scroll bar makes the page a little smaller just after it opens: measure it at rest.
      await settled(s, `document.querySelector('.pane.focused .page[data-page="1"]').getBoundingClientRect().width`);
      const at = await s.js(`(() => { const p = document.querySelector('.pane.focused .page[data-page="1"]').getBoundingClientRect(); return { l: p.left, t: p.top, k: p.width / ${width} }; })()`);
      // The line "شبکه‌های عصبی مصنوعی (Artificial Neural Networks - ANN) …", its first three words.
      const ann = chars.join("").indexOf("(Artificial");
      const line = text.lines.find((l) => l.start <= ann && ann < l.end);
      const [w1, , w3] = text.words.filter((w) => w.start >= line.start && w.end <= line.end);
      const x = (i, f) => at.l + (text.boxes[i][0] + (text.boxes[i][2] - text.boxes[i][0]) * f) * at.k;
      const y = at.t + ((line.rect.y0 + line.rect.y1) / 2) * at.k;
      // From the right of the first letter of the first word to the left of the last letter of the third.
      const [from, to] = [x(w1.start, 0.85), x(w3.end - 1, 0.15)];
      await mouse("mousePressed", from, y);
      for (let i = 1; i <= 8; i++) await mouse("mouseMoved", from + ((to - from) * i) / 8, y);
      await mouse("mouseReleased", to, y);
      await sleep(250);
      const copied = await s.js(`(() => {
        const dt = new DataTransfer(); const ev = new ClipboardEvent("copy", { clipboardData: dt, bubbles: true, cancelable: true });
        document.querySelector(".pane.focused .scroller").dispatchEvent(ev);
        return dt.getData("text/plain");
      })()`);
      await s.shot("selection-persian.png");
      const want = chars.slice(w1.start, w3.end).join("");
      check("a_persian_selection_copies_in_reading_order", ann >= 0 && want.startsWith("شبکه") && copied.replace(/\s+/g, " ").trim() === want, { persian: { copied, want } });
    } finally {
      await s.close();
      await sleep(500);
    }
  }

  // Dragging over an equation, from one empty place in it to another, selects the equation and nothing
  // from elsewhere on the page (0.2.1 took words from the top of it).
  {
    const s = await t.launch({ args: [papers.paper], data: t.dir("selection-equation"), webview: t.dir("selection-equation-webview") });
    const mouse = (type, x, y) => s.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    try {
      await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 20000);
      const file = (await s.call("workspace.list_papers", { limit: 5, offset: 0, sort: "added" }))[0].file;
      const info = await s.call("document.info", { file });
      const { equations } = await s.call("document.contents", { file });
      const seen = [];
      for (const { rect } of equations.filter((e) => e.rect.page > 1).slice(0, 5)) {
        const text = await s.call("document.text", { file, page: rect.page });
        const inside = text.boxes.flatMap((b, i) => (b && (b[0] + b[2]) / 2 > rect.x0 - 1 && (b[0] + b[2]) / 2 < rect.x1 + 1 && (b[1] + b[3]) / 2 > rect.y0 - 1 && (b[1] + b[3]) / 2 < rect.y1 + 1 ? [i] : []));
        if (inside.length < 6) continue;
        // To its page, then so that the equation is in the middle of the view.
        await s.js(`(() => { const e = document.querySelector(".pane.focused .scroller"); e.scrollTop = (e.scrollHeight * ${rect.page - 1}) / ${info.pages}; })()`);
        const page = `document.querySelector('.pane.focused .page[data-page="${rect.page}"]')`;
        await s.until(`${page}?.querySelectorAll(".text-layer span").length >= ${text.words.length} ? true : null`, 15000);
        await s.js(`(() => { const e = document.querySelector(".pane.focused .scroller"); const v = e.getBoundingClientRect(); const p = ${page}.getBoundingClientRect(); e.scrollTop += p.top + ${(rect.y0 + rect.y1) / 2} * p.width / ${findWidth(info)} - v.top - v.height / 2; })()`);
        await settled(s, `document.querySelector(".pane.focused .scroller").scrollTop`);
        // Two places in it with no word under them: the leftmost and the rightmost.
        const [from, to] = await s.js(`(() => {
          const p = ${page}.getBoundingClientRect(); const k = p.width / ${findWidth(info)}; const all = [];
          for (let a = 0; a <= 40; a++) for (let c = 1; c <= 5; c++) {
            const x = p.left + (${rect.x0} + (${rect.x1 - rect.x0} * a) / 40) * k; const y = p.top + (${rect.y0} + (${rect.y1 - rect.y0} * c) / 6) * k;
            const on = document.elementFromPoint(x, y);
            if (on?.classList.contains("text-layer")) all.push({ x, y });
          }
          return [all[0] ?? null, all.at(-1) ?? null];
        })()`);
        if (!from || !to || to.x - from.x < 40) continue;
        await mouse("mousePressed", from.x, from.y);
        for (let i = 1; i <= 8; i++) await mouse("mouseMoved", from.x + ((to.x - from.x) * i) / 8, from.y + ((to.y - from.y) * i) / 8);
        await mouse("mouseReleased", to.x, to.y);
        await sleep(250);
        const copied = await s.js(`(() => { const dt = new DataTransfer(); document.querySelector(".pane.focused .scroller").dispatchEvent(new ClipboardEvent("copy", { clipboardData: dt, bubbles: true, cancelable: true })); return dt.getData("text/plain"); })()`);
        const whole = Array.from(text.text).slice(inside[0], inside.at(-1) + 1).join("").replace(/\s+/g, "");
        if (seen.length === 0) await s.shot("selection-equation.png");
        seen.push({ copied, whole, good: copied.length > 0 && whole.includes(copied.replace(/\s+/g, "")) });
      }
      check("a_drag_over_an_equation_stays_in_it", seen.length >= 2 && seen.every((e) => e.good), { equations: seen });
    } finally {
      await s.close();
      await sleep(500);
    }
  }

  /** The first page width anywhere in `document.info`. */
  function findWidth(v) {
    if (v && typeof v === "object") {
      if (typeof v.width === "number" && v.width > 50) return v.width;
      for (const x of Object.values(v)) {
        const w = findWidth(x);
        if (w) return w;
      }
    }
    return null;
  }
});
