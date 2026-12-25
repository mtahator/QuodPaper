// Design review screenshots (P1.MD.QA.1, guideline §15): the main screens in all five themes,
// plus the kit gallery, and the accessibility checks of guideline §13 that a DOM can answer:
// every control has a name (buttons, fields, lists; on every page of the settings too), every icon-only
// button a tooltip, and the top bar fits on one row.
//
//   node e2e/screens.mjs <reader.exe> <scratch-dir> <out-dir>

import { sleep, suite } from "./lib.mjs";

await suite("screens", async (t) => {
  const { check, report } = t;
  const paper = t.paper("arxiv-2111.12066v2.pdf");
  const themes = { light: "Light", sepia: "Sepia", dark: "Dark", night: "Night", contrast: "High contrast" };
  /** Controls without a name, icon buttons without a tooltip; whether the top bar wraps. */
  const AUDIT = `(() => {
    // The name a screen reader says; a placeholder is none, it goes with the first letter.
    const words = (e) => { const c = e.cloneNode(true); c.querySelectorAll("select, input, textarea, [aria-hidden=true]").forEach((x) => x.remove()); return c.textContent.trim(); };
    const named = (e) => !!((e.getAttribute("aria-label") || "").trim()
      || (e.getAttribute("aria-labelledby") || "").split(/\\s+/).some((id) => id && document.getElementById(id)?.textContent.trim())
      || [...(e.labels ?? [])].some(words)
      || (e.matches("button, [role=button]") && (e.textContent.trim() || (e.title || "").trim())));
    const unnamed = [...document.querySelectorAll("button, select, input:not([type=hidden]), textarea, [role=button], [contenteditable=true]")]
      .filter((e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== "hidden" && !named(e)).map((e) => e.outerHTML.slice(0, 120));
    const untipped = [...document.querySelectorAll("button.ep-icon-button")].filter((b) => b.offsetParent !== null && !b.dataset.tip).map((b) => b.getAttribute("aria-label"));
    const bar = document.querySelector(".topbar");
    return { unnamed, untipped, topbar_height: bar ? bar.getBoundingClientRect().height : null, topbar_overflows: bar ? bar.scrollWidth > bar.clientWidth + 1 : null };
  })()`;

  await t.phase("exception", async () => {
    const s = await t.launch({ args: [paper] });
    await s.until(`document.querySelectorAll(".pane.focused .page[data-page='1'] .text-layer span").length > 100`, 30000);
    await sleep(800);
    // A few marks and notes so the screens show them.
    await s.js(`(async () => {
      const call = (command, input) => window.__TAURI_INTERNALS__.invoke("bus_call", { command, input, deadlineMs: null, approved: [] });
      const p = (await call("workspace.list_papers", {}))[0];
      const now = Date.now();
      const base = { opacity: 1, width: 1.5, body: "", created_ms: now, modified_ms: now, category: null };
      const q = (x0, y0, x1, y1) => ({ page: 1, p: [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x0, y: y1 }, { x: x1, y: y1 }] });
      await call("document.annotations_apply", { paper: p.id, ops: [
        { op: "add", annotation: { ...base, id: "ep-s1", page: 1, kind: "highlight", color: "#ffd400", rect: { page: 1, x0: 72, y0: 300, x1: 280, y1: 312 }, quads: [q(72, 300, 280, 312)], text: "sample", body: "Key definition of the method." } },
        { op: "add", annotation: { ...base, id: "ep-s2", page: 1, kind: "note", color: "#74c0fc", rect: { page: 1, x0: 300, y0: 420, x1: 320, y1: 440 }, body: "Compare with the baseline in Section 4." } },
      ] });
      await call("workspace.save_notes", { paper: p.id, text: "# Reading notes\\n\\n> The model is trained on simulated data.\\n> [p. 1](loc:1/300/ep-s1)\\n\\n- Check the **loss weights**\\n- Inline math $\\\\lambda = 0.1$" });
    })()`);
    await s.key("Escape");
    for (const [theme, label] of Object.entries(themes)) {
      await s.theme(label);
      // Reading, with the notes panel open.
      await s.js(`(() => { const b = document.querySelector('.topbar [aria-label="Notes"]'); if (b && b.getAttribute("aria-pressed") !== "true") b.click(); })()`);
      await sleep(1200);
      await s.shot(`md-reading-${theme}.png`);
      if (theme === "light") report.audit_reading = await s.js(AUDIT);
    }
    // Dark app with pages in their original colours (theme and paper are separate choices).
    await s.theme("Dark");
    await s.theme("Original colours");
    await sleep(1500);
    await s.shot("md-dark-app-original-paper.png");
    const truePages = await s.js(`({ paper: document.documentElement.dataset.paper, theme: document.documentElement.dataset.theme, images: document.querySelectorAll(".pane.focused img.page-canvas").length, recoloured: document.querySelectorAll(".pane.focused canvas.page-canvas").length })`);
    check("dark_app_true_colour_pages", truePages.theme === "dark" && truePages.paper === "original" && truePages.images > 0 && truePages.recoloured === 0, truePages);
    await s.theme("Match the app");
    // Light: the tool flyout, the selection bar, a card, the margin view, focus mode, the library.
    await s.theme("Light");
    await s.js(`document.querySelector('.tool-rail [data-tool="highlight"]').click()`);
    await sleep(400);
    await s.shot("md-tool-flyout.png");
    await s.key("Escape");
    await s.js(`document.querySelector('.tool-rail [data-tool="select"]').click()`);
    await s.selectText({ from: 80, to: 88, page: 1 });
    await s.until(`document.querySelector(".selection-bar")`);
    await s.shot("md-selection-bar.png");
    report.audit_selection = await s.js(AUDIT);
    await s.js(`getSelection().removeAllRanges()`);
    await s.key("m", { ctrl: true, shift: true });
    await sleep(600);
    await s.shot("md-margin-view.png");
    await s.js(`document.querySelector(".margin-card")?.click()`);
    await sleep(500);
    await s.shot("md-card.png");
    report.audit_card = await s.js(AUDIT);
    await s.key("m", { ctrl: true, shift: true });
    await s.key("F11");
    await sleep(500);
    await s.shot("md-focus.png");
    await s.key("F11");
    await s.key("l", { ctrl: true });
    await sleep(600);
    await s.shot("md-library.png");
    report.audit_library = await s.js(AUDIT);
    await s.key("l", { ctrl: true });
    // Every page of the settings, and the side panel's.
    await s.key(",", { ctrl: true });
    await s.until(`document.querySelector(".ep-dialog .settings") ? true : null`, 5000);
    const pages = await s.js(`[...document.querySelectorAll(".settings-tab")].map((b) => b.dataset.page)`);
    for (const page of pages) {
      await s.js(`document.querySelector('.settings-tab[data-page="${page}"]').click()`);
      await sleep(500);
      report[`audit_settings_${page}`] = await s.js(AUDIT);
    }
    await s.press("Escape", "Escape", 27);
    await s.js(`document.querySelector(".side.left") || document.querySelector('.topbar [aria-label^="Side panel"]').click()`);
    await s.until(`document.querySelector('.side.left [role="tab"]') ? true : null`, 4000);
    const tabs = await s.js(`document.querySelectorAll('.side.left [role="tab"]').length`);
    for (let i = 0; i < tabs; i++) {
      await s.js(`document.querySelectorAll('.side.left [role="tab"]')[${i}].click()`);
      await sleep(400);
      report[`audit_side_${i}`] = await s.js(AUDIT);
    }
    // The kit gallery.
    await s.js(`location.hash = "#gallery"; location.reload()`);
    await sleep(2500);
    await s.shot("md-gallery-light.png");
    await s.js(`document.querySelector('.ep-segmented [aria-label="dark"]').click()`);
    await sleep(300);
    await s.shot("md-gallery-dark.png");
    await s.js(`document.querySelector('.ep-segmented [aria-label="light"]').click(); location.hash = ""; location.reload()`);
    await sleep(1500);
  });

  for (const k of Object.keys(report).filter((k) => k.startsWith("audit_"))) {
    const a = report[k];
    check(`${k}_named`, a && a.unnamed.length === 0 && a.untipped.length === 0, a);
  }
  const audits = Object.entries(report).filter(([k]) => k.startsWith("audit_"));
  const settings = audits.filter(([k]) => k.startsWith("audit_settings_")).length;
  check("every_control_has_a_name", settings >= 6 && audits.every(([, a]) => a?.unnamed?.length === 0), { settings, unnamed: audits.flatMap(([k, a]) => (a?.unnamed ?? ["no audit"]).map((x) => `${k}: ${x}`)).slice(0, 10) });
  check("topbar_one_row", report.audit_reading && report.audit_reading.topbar_overflows === false && report.audit_reading.topbar_height <= 41, report.audit_reading);
});
