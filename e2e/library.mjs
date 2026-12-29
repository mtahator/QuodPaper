// End-to-end check of the library and printing (design language §17.9, §17.10).
//
//   node e2e/library.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Library: list and cover views, rename in place (Ctrl+Z takes it back), remove with Undo. Printing: Ctrl+P opens the
// print sheet, and the real print dialog comes up with the paper in it (it is cancelled: nothing is
// ever sent to a printer).
// Zotero (plan C2): a collection of a sample Zotero data folder is imported through the sheet.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer as createHttpServer } from "node:http";
import { createServer } from "node:net";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

import { askPage, shownPages } from "./lib/app.mjs";
import { sleep, suite } from "./lib.mjs";

await suite("library", async (t) => {
  const { check, out, scratch } = t;
  const papers = [t.paper("arxiv-2111.12066v2.pdf"), t.document("product-manual.pdf")];
  // A Zotero data folder from the sample (fixtures/zotero), found as the usual one; nothing answers
  // on the local API's port, so the sheet reads a copy of the folder.
  const zotero = t.dir("zotero");
  mkdirSync(zotero, { recursive: true });
  for (const [file, sql] of [["zotero.sqlite", "sample.sql"], ["better-bibtex.sqlite", "better-bibtex.sql"]]) {
    const db = new DatabaseSync(join(zotero, file));
    db.exec(readFileSync(t.file("fixtures/zotero", sql), "utf8"));
    db.close();
  }
  for (const [key, file] of [["ATT1", "lovelace.pdf"], ["ATT2", "turing.pdf"]]) {
    mkdirSync(join(zotero, "storage", key), { recursive: true });
    // Not a paper already in the library: the import must add it.
    writeFileSync(join(zotero, "storage", key, file), `%PDF-1.4\n% ${file}\n`);
  }
  const zoteroBefore = readFileSync(join(zotero, "zotero.sqlite"));
  const closedPort = await new Promise((done) => {
    const srv = createServer().listen(0, "127.0.0.1", () => {
      const p = srv.address().port;
      srv.close(() => done(p));
    });
  });
  process.env.EP_ZOTERO_DIR = zotero;
  process.env.EP_ZOTERO_PORT = String(closedPort);
  // Servers' keys stay in memory, never in the person's Credential Manager.
  process.env.EP_KEYSTORE = "memory";
  // Opened with three files, the middle one not a PDF: the other two are still added and opened, and
  // one message names the bad one, without its folder.
  const notPdf = t.dir("library-notes-renamed.pdf");
  writeFileSync(notPdf, "Just text, named .pdf\n");
  const s = await t.launch({ args: [papers[0], notPdf, papers[1]] });
  const key = (k, code, vk, modifiers = 0) => s.press(k, code, vk, modifiers);

  try {
    await s.until(`document.querySelectorAll(".tab").length === 2 ? true : null`, 20000);
    const banner = await s.until(`document.querySelector(".ep-banner")?.textContent || null`, 10000);
    check("each_file_of_a_batch_is_added_on_its_own", !!banner && banner.includes("library-notes-renamed.pdf was not added (not a PDF)") && !banner.includes(scratch), { banner });
    await s.js(`document.querySelector(".ep-banner button")?.click()`);
    await s.until(`document.querySelector(".pane.focused img.page-canvas")`, 20000);

    // Printing (design language §17.9): Ctrl+P, pages 2-4, Print. The dialog is the web view's own page
    // over a window that holds the PDF; it says how many sheets it prints. Cancel puts both away.
    const inDialog = (expression) => `(() => { const all = []; const walk = (n) => { for (const e of n.querySelectorAll("*")) { all.push(e); if (e.shadowRoot) walk(e.shadowRoot); } }; walk(document); ${expression} })()`;
    const print = async (range) => {
      const [port, begun] = [s.port, Date.now()];
      await s.js(`document.querySelector(".pane.focused .scroller").focus()`);
      await key("p", "KeyP", 80, 2);
      const sheet = !!(await s.until(`document.querySelector('.ep-dialog[aria-label="Print"]') ? true : null`, 5000));
      if (range) await s.js(`(() => { const i = document.querySelector(".print-range .ep-input"); i.focus(); i.value = ${JSON.stringify(range)}; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
      await s.js(`[...document.querySelectorAll(".ep-dialog button")].find((b) => b.textContent.trim() === "Print").click()`);
      const clicked = Date.now();
      let [dialog, sheets, ms] = [null, null, null];
      while (!sheets && Date.now() - clicked < 30000) {
        dialog = (await shownPages(port)).find((p) => p.url.startsWith("edge://print"));
        const text = dialog && (await askPage(dialog, inDialog(`return all.filter((e) => !e.children.length).map((e) => e.textContent).join(" ");`)).catch(() => ""));
        sheets = Number(/(\d+)\s+sheets?/.exec(text ?? "")?.[1]) || null;
        ms = Date.now() - clicked;
        if (!sheets) await sleep(50);
      }
      const closedSheet = await s.js(`!document.querySelector('.ep-dialog[aria-label="Print"]')`);
      const paper = (await shownPages(port)).find((p) => p.url.includes("/print/"));
      const look = async () => paper && askPage(paper, "document.visibilityState").catch(() => "gone");
      const before = await look();
      if (dialog) await askPage(dialog, inDialog(`const b = all.find((e) => e.matches("fluent-button.cancel, .cancel-button")) ?? all.find((e) => /button/i.test(e.tagName) && e.textContent.trim() === "Cancel"); b?.click(); return !!b;`)).catch(() => {});
      let after = before;
      for (let i = 0; i < 100 && after === "visible"; i++) {
        await sleep(100);
        after = await look();
      }
      return { sheet, closedSheet, sheets, ms, before, after, whole: Date.now() - begun };
    };
    // (On a Mac and on Linux the dialog is the system's own, which no page can look into.)
    if (!s.webkit) {
      const pages = await s.js(`Number(/\\/\\s*(\\d+)/.exec([...document.querySelectorAll(".topbar *")].map((e) => (e.children.length ? "" : e.textContent)).join(" "))?.[1])`);
      const [some, whole] = [await print("2-4"), await print("")];
      check("print_prints_the_chosen_pages", some.sheet && some.closedSheet && some.sheets === 3 && pages > 3 && whole.sheets === pages, { pages, some, whole });
      check("the_print_window_goes_with_its_dialog", [some, whole].every((p) => p.before === "visible" && p.after !== "visible"), { some, whole });
      check("the_app_goes_on_after_printing", (await s.js(`document.querySelectorAll(".tab").length`)) === 2);
    }

    // Library: covers view with first pages.
    await s.js(`document.querySelector('.topbar [aria-label="Library"]').click()`);
    await s.until(`document.querySelector(".library-view")`);
    await s.js(`document.querySelector('.library-tools [aria-label="Covers"]').click()`);
    const covers = await s.until(`(() => { const i = [...document.querySelectorAll(".paper-cover .cover-page img")]; return i.length >= 2 && i.every((x) => x.complete && x.naturalWidth > 50) ? i.length : null; })()`, 15000).catch(() => null);
    await s.shot("library-covers.png");
    check("covers_view", covers >= 2, { covers });

    // Rename from the paper's menu.
    await s.js(`[...document.querySelectorAll(".paper-cover")].find((c) => c.textContent.includes("Brewline")).querySelector('[aria-label="More for this paper"]').click()`);
    await s.js(`[...document.querySelectorAll(".ep-menu-item")].find((b) => b.textContent.includes("Rename")).click()`);
    await s.until(`document.querySelector(".rename-field")`);
    await s.js(`(() => { const i = document.querySelector(".rename-field"); i.value = "Grinder manual"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    await key("Enter", "Enter", 13);
    const renamed = await s.until(`[...document.querySelectorAll(".cover-title")].some((x) => x.textContent === "Grinder manual") ? true : null`, 5000).catch(() => null);
    check("rename", !!renamed, {});

    // Ctrl+Z takes the rename back; pressed again there is nothing more of it to undo.
    const names = `[...document.querySelectorAll(".cover-title")].map((x) => x.textContent)`;
    const has = (title) => s.until(`${names}.includes(${JSON.stringify(title)}) ? true : null`, 5000).catch(() => null);
    const rename = async (title) => {
      await s.js(`[...document.querySelectorAll(".paper-cover")].find((c) => /Brewline|Grinder manual/.test(c.textContent)).querySelector('[aria-label="More for this paper"]').click()`);
      await s.js(`[...document.querySelectorAll(".ep-menu-item")].find((b) => b.textContent.includes("Rename")).click()`);
      await s.until(`document.querySelector(".rename-field")`);
      await s.js(`(() => { const i = document.querySelector(".rename-field"); i.focus(); i.select(); })()`);
      await s.send("Input.insertText", { text: title });
    };
    await s.js(`document.activeElement?.blur()`);
    await key("z", "KeyZ", 90, 2);
    const undone = await s.until(`${names}.some((x) => x.includes("Brewline")) ? ${names} : null`, 5000).catch(() => null);
    await key("z", "KeyZ", 90, 2);
    await sleep(400);
    const twice = await s.js(names);
    check("a_rename_is_undone_with_ctrl_z", !!undone && !undone.includes("Grinder manual") && JSON.stringify(twice) === JSON.stringify(undone), { undone, twice });

    // While a name is typed, Ctrl+Z belongs to the field: the rename before it stays.
    await rename("Grinder manual");
    await key("Enter", "Enter", 13);
    await has("Grinder manual");
    await rename("Something else");
    await key("z", "KeyZ", 90, 2);
    await sleep(400);
    const typed = await s.js(`document.querySelector(".rename-field")?.value ?? null`);
    await key("Escape", "Escape", 27);
    const keeps = await has("Grinder manual");
    check("ctrl_z_in_a_field_stays_in_the_field", typed !== null && typed !== "Something else" && !!keeps, { typed, keeps });

    // Remove with the Delete key, then Undo from the toast.
    await s.js(`[...document.querySelectorAll(".paper-cover")].find((c) => c.textContent.includes("Grinder manual")).focus()`);
    // The rename lists the papers again, which can take the focus with it.
    await s.until(`(() => { const c = [...document.querySelectorAll(".paper-cover")].find((x) => x.textContent.includes("Grinder manual")); if (c && c === document.activeElement) return true; c?.focus(); return null; })()`, 3000).catch(() => null);
    await key("Delete", "Delete", 46);
    const gone = await s.until(`document.querySelectorAll(".paper-cover").length === 1 ? true : null`, 5000).catch(() => null);
    const tabsAfter = await s.js(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.list_papers", input: {}, deadlineMs: null, approved: [] }).then((p) => p.length)`);
    await s.js(`[...document.querySelectorAll(".ep-toast button, [role=status] button")].find((b) => b.textContent.includes("Undo"))?.click()`);
    const back = await s.until(`document.querySelectorAll(".paper-cover").length === 2 ? true : null`, 5000).catch(() => null);
    check("remove_and_undo", !!gone && !!back && tabsAfter === 1, { removed: !!gone, papers_listed_after_remove: tabsAfter, restored: !!back });

    // The Undo stays 10 s, not 5 (design language §17.10), and Ctrl+Z on the Library does the same.
    await s.js(`[...document.querySelectorAll(".paper-cover")].find((c) => c.textContent.includes("Grinder manual")).focus()`);
    await key("Delete", "Delete", 46);
    const goneAgain = await s.until(`document.querySelectorAll(".paper-cover").length === 1 ? true : null`, 5000).catch(() => null);
    await sleep(6500);
    const stays = await s.js(`[...document.querySelectorAll(".ep-toast button")].some((b) => b.textContent.includes("Undo"))`);
    await s.js(`document.activeElement?.blur()`);
    await key("z", "KeyZ", 90, 2);
    const backByKey = await s.until(`document.querySelectorAll(".paper-cover").length === 2 ? true : null`, 5000).catch(() => null);
    const toastGone = await s.js(`!document.querySelector(".ep-toast")`);
    check("undo_stays_10_s_and_ctrl_z_undoes_a_removal", !!goneAgain && stays === true && !!backByKey && toastGone === true, { removed: !!goneAgain, stays, restored: !!backByKey, toastGone });

    // Behind a dialog, with the focus on nothing, the keys of the Library do nothing.
    const chosen = `document.querySelectorAll(".paper-cover.selected").length`;
    await s.js(`document.activeElement?.blur()`);
    await key("a", "KeyA", 65, 2);
    const both = await s.until(`${chosen} === 2 ? 2 : null`, 3000).catch(() => null);
    await s.js(`[...document.querySelectorAll(".library-bar button")].find((b) => b.textContent.trim() === "From the web").click()`);
    await s.until(`document.querySelector(".ep-dialog")`, 3000).catch(() => null);
    await s.js(`document.activeElement?.blur()`);
    await key("Delete", "Delete", 46);
    await sleep(800);
    const behind = await s.js(`({ dialog: !!document.querySelector(".ep-dialog"), papers: document.querySelectorAll(".paper-cover").length, chosen: ${chosen} })`);
    await key("Escape", "Escape", 27);
    await s.until(`document.querySelector(".ep-dialog") ? null : true`, 3000).catch(() => null);
    const still = await s.js(chosen);
    check("keys_do_nothing_behind_a_dialog", both === 2 && behind.dialog && behind.papers === 2 && behind.chosen === 2 && still === 2, { both, behind, still });
    await key("Escape", "Escape", 27);

    // The list view is remembered across the switch.
    await s.js(`document.querySelector('.library-tools [aria-label="List"]').click()`);
    const list = await s.until(`document.querySelectorAll(".paper-list .paper-item").length || null`, 3000).catch(() => null);
    check("list_view", list === 2, { items: list });

    // Import the "Computing" collection from Zotero: its book has a PDF, its other item none.
    const sheet = await s.js(`(async () => {
      const button = [...document.querySelectorAll(".library-bar button")].find((b) => b.textContent.trim() === "From Zotero");
      const t0 = performance.now();
      button.click();
      while (performance.now() - t0 < 5000) {
        const text = document.querySelector(".zotero-sheet")?.textContent;
        if (text) return { ms: Math.round(performance.now() - t0), text: text.slice(0, 120) };
        await new Promise((r) => requestAnimationFrame(r));
      }
      return null;
    })()`);
    check("the_sheet_opens_at_once", !!sheet && sheet.ms < 100, { sheet });
    const listed = await s.until(`document.querySelectorAll(".zotero-collections li").length >= 3 ? document.querySelectorAll(".zotero-collections li").length : null`, 15000).catch(() => null);
    await s.js(`[...document.querySelectorAll(".zotero-collections label")].find((l) => l.textContent.startsWith("Computing")).querySelector("input").click()`);
    await s.js(`[...document.querySelectorAll(".ep-dialog button")].find((b) => b.textContent.trim() === "Import").click()`);
    const done = await s.until(`document.querySelector(".zotero-done")?.textContent ?? null`, 15000).catch(() => null);
    await key("Escape", "Escape", 27);
    const call = (command, input) => s.js(`window.__TAURI_INTERNALS__.invoke("bus_call", { command: ${JSON.stringify(command)}, input: ${JSON.stringify(input)}, deadlineMs: null, approved: [] })`);
    const all = await call("workspace.list_papers", {});
    const turing = all.find((p) => p.title === "On Computable Numbers");
    const folders = await call("workspace.list_collections", null);
    check("zotero_import", listed >= 3 && !!done && done.startsWith("Added 1;") && !!turing && turing.external?.[0]?.key === "ITEM2" && folders.some((f) => f.name === "Computing") && readFileSync(join(zotero, "zotero.sqlite")).equals(zoteroBefore), {
      listed,
      done,
      title: turing?.title,
      folders: folders.map((f) => f.name),
    });

    // Where models run (plan C3): Settings → AI model. A server is added (its key kept out of
    // every answer), Hybrid is chosen and kept by the engine, then back to Local; a paper is
    // kept offline from its menu and the status line says so when it is read.
    await key(",", "Comma", 188, 2);
    await s.until(`document.querySelector(".ep-dialog .settings")`, 5000);
    await s.js(`document.querySelector('.settings-tab[data-page="llm"]').click()`);
    await s.until(`document.querySelector(".settings-page:not([hidden]) .server-add")`, 10000);
    await s.js(`document.querySelector(".server-add summary").click()`);
    const typeInto = (label, text) =>
      s.js(`(() => { const r = [...document.querySelectorAll(".server-add label")].find((l) => l.textContent.startsWith(${JSON.stringify(label)})); const i = r.querySelector("input"); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    await typeInto("Name", "University");
    // A server that answers: work goes only to a model that passed its check.
    const gpu = createHttpServer((q, r) => {
      q.resume();
      q.on("end", () => {
        r.writeHead(200, { "content-type": "text/event-stream" });
        r.end(`data: ${JSON.stringify({ choices: [{ delta: { content: "Hello" }, finish_reason: "stop" }] })}\n\ndata: [DONE]\n\n`);
      });
    });
    await new Promise((done) => gpu.listen(0, "127.0.0.1", done));
    await typeInto("Address", `http://127.0.0.1:${gpu.address().port}`);
    await typeInto("Key", "e2e-secret-key");
    // The models to use, each with its work: one reads and chats, the other explains.
    const model = (i, text) =>
      s.js(`(() => { const e = document.querySelectorAll('.server-model-row input[aria-label="Model name"]')[${i}]; e.value = ${JSON.stringify(text)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    const work = (i, kind) => s.js(`[...document.querySelectorAll(".server-model-row")][${i}].querySelectorAll(".server-model-kinds label").forEach((l) => l.textContent.startsWith(${JSON.stringify(kind)}) && l.querySelector("input").click())`);
    await model(0, "moonshotai/kimi-k2");
    await work(0, "Reading");
    await work(0, "Chat answers");
    await s.js(`[...document.querySelectorAll(".server-model-rows button")].find((b) => b.textContent.includes("Another model")).click()`);
    await s.until(`document.querySelectorAll(".server-model-row").length === 2 ? true : null`, 3000);
    await model(1, "anthropic/claude-opus-5.5");
    await work(1, "Explanations");
    // It waits while the folders of models are searched.
    await s.until(`[...document.querySelectorAll(".server-add button")].find((b) => b.textContent.includes("Add a server")).disabled ? null : true`, 20000).catch(() => null);
    await s.js(`[...document.querySelectorAll(".server-add button")].find((b) => b.textContent.includes("Add a server")).click()`);
    const added = await s.until(`document.querySelector(".server-row")?.textContent ?? null`, 5000).catch(() => null);
    const routed = await s.until(`document.querySelectorAll(".ai-card").length === 2 ? true : null`, 10000).catch(() => null);
    // Each model is tried before it gets its work.
    let first;
    for (let i = 0; i < 60 && !(first = await call("inference.models", null)).routes?.explain?.includes("/anthropic/"); i++) await sleep(250);
    gpu.closeAllConnections();
    gpu.close();
    const sid = first.servers?.[0]?.id;
    check("server_models_and_their_work", !!routed && first.runs === "local" && JSON.stringify(first.servers?.[0]?.models) === JSON.stringify(["moonshotai/kimi-k2", "anthropic/claude-opus-5.5"]) && first.routes?.reading === `${sid}/moonshotai/kimi-k2` && first.chat?.[0] === `${sid}/moonshotai/kimi-k2` && first.routes?.explain === `${sid}/anthropic/claude-opus-5.5` && first.routes?.notes === "off", {
      runs: first.runs,
      models: first.servers?.[0]?.models,
      routes: first.routes,
    });
    await s.js(`document.querySelector('.mode-card input[value="hybrid"]').click()`);
    const hybrid = await s.until(`document.querySelector('.mode-card input[value="hybrid"]:checked') ? true : null`, 5000).catch(() => null);
    const models = await call("inference.models", null);
    await s.js(`document.querySelector('.mode-card input[value="local"]').click()`);
    const local = await s.until(`document.querySelector('.mode-card input[value="local"]:checked') ? true : null`, 5000).catch(() => null);
    const after = await call("inference.models", null);
    await key("Escape", "Escape", 27);
    check("where_models_run", !!added && added.includes("key kept") && !!hybrid && models.runs === "hybrid" && models.servers?.[0]?.name === "University" && !JSON.stringify(models).includes("e2e-secret-key") && !!local && after.runs === "local", {
      added,
      runs: [models.runs, after.runs],
    });

    await s.js(`[...document.querySelectorAll(".paper-item")].find((c) => c.textContent.includes("Grinder manual")).querySelector('[aria-label="More for this paper"]').click()`);
    await s.js(`[...document.querySelectorAll(".ep-menu-item")].find((b) => b.textContent.includes("Keep offline")).click()`);
    const marked = await s.until(`[...document.querySelectorAll(".paper-item")].find((c) => c.textContent.includes("Grinder manual"))?.querySelector(".offline-mark") ? true : null`, 5000).catch(() => null);
    const grinder = (await call("workspace.list_papers", {})).find((p) => p.title === "Grinder manual");
    const gap = await call("workspace.air_gap", { papers: [grinder?.id] });
    const sensitivity = await call("knowledge.sensitivity", { papers: [grinder?.id], files: [] });
    check("keep_offline", !!marked && grinder?.air_gapped === true && gap.air_gapped === true && sensitivity.local_only === true, { marked: !!marked, gap, sensitivity });

    // Supplementary files (plan C7): a sheet attached to a paper is listed under it and opens beside
    // the paper in a grid that searches and sorts. (Picking files is the system dialog, so the step
    // attaches through the bus, as the dialog's choice does.)
    const sheetFile = t.dir("Supplementary Data 1.csv");
    writeFileSync(sheetFile, ["gene,tissue,score", ...Array.from({ length: 5000 }, (_, i) => `g${i},${i % 2 ? "lung" : "liver"},${(i * 37) % 1000}`)].join("\r\n"));
    const attached = await call("workspace.attach", { paper: grinder?.id, path: sheetFile });
    const listedFile = await s.until(`[...document.querySelectorAll(".paper-item")].find((c) => c.textContent.includes("Grinder manual"))?.querySelector(".paper-file")?.textContent ?? null`, 8000).catch(() => null);
    await s.js(`[...document.querySelectorAll(".paper-item")].find((c) => c.textContent.includes("Grinder manual")).querySelector(".paper-file").click()`);
    const counted = await s.until(`document.querySelector(".sheet-view .muted")?.textContent?.includes("5000 of 5000") ? document.querySelectorAll(".sheet-view .sheet-cell").length : null`, 10000).catch(() => null);
    await s.js(`(() => { const i = document.querySelector('.sheet-view [aria-label="Search the sheet"]'); i.value = "lung"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    const lung = await s.until(`document.querySelector(".sheet-view .muted")?.textContent?.includes("2500 of 5000") ? true : null`, 5000).catch(() => null);
    await s.js(`document.querySelector('.sheet-view [aria-label="Sort by score"]').click()`);
    const firstScore = await s.until(`document.querySelectorAll(".sheet-view .sheet-body .sheet-cell")[2]?.textContent ?? null`, 5000).catch(() => null);
    await s.js(`document.querySelector('.sheet-view [aria-label="Close"]').click()`);
    check("supplementary_sheet", attached?.kind === "csv" && listedFile?.includes("Supplementary Data 1.csv") && counted > 0 && counted < 5000 * 3 && !!lung && firstScore === "1", { listedFile, drawn: counted, lung: !!lung, firstScore });

    // All highlights in one place (P1.M7.UI.4): a comment on a paper is listed, found by its words,
    // and opens the paper.
    await call("document.annotations_apply", { paper: grinder?.id, ops: [{ op: "add", annotation: { id: "e2e-mark", page: 1, kind: "highlight", rect: { page: 1, x0: 72, y0: 100, x1: 200, y1: 112 }, quads: [{ page: 1, p: [{ x: 72, y: 100 }, { x: 200, y: 100 }, { x: 200, y: 112 }, { x: 72, y: 112 }] }], color: "#5fb236", opacity: 1, width: 1, body: "burrs need cleaning", text: "grinder", created_ms: 0, modified_ms: 0 } }] });
    await s.js(`document.querySelector(".library-nav .nav-highlights").click()`);
    const markListed = await s.until(`[...document.querySelectorAll(".highlights-view .highlight-row")].some((r) => r.textContent.includes("burrs need cleaning")) ? true : null`, 15000).catch(() => null);
    await s.js(`(() => { const i = document.querySelector('.highlights-view [type=search]'); i.value = "burrs cleaning"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
    const found = await s.until(`document.querySelectorAll(".highlights-view .highlight-row").length === 1 ? true : null`, 3000).catch(() => null);
    await s.js(`document.querySelector(".highlights-view .highlight-row").click()`);
    const opened = await s.until(`document.querySelector(".viewer-host, .pane .page") ? true : null`, 10000).catch(() => null);
    check("all_highlights_in_one_place", !!markListed && !!found && !!opened, { listed: !!markListed, found: !!found, opened: !!opened });
    await s.js(`document.querySelector('[aria-label="Library"], .tab-library')?.click()`);

    // The library as files (plan C10): a folder that works without the app. (The folder dialog is
    // the system's, so the step asks through the bus, as the dialog's choice does.)
    const filesDir = t.dir("library-files");
    const written = await call("publishing.export_library", { folder: filesDir });
    const bib = readFileSync(join(filesDir, "library.bib"), "utf8");
    const pdfs = written.files.filter((f) => f.startsWith("papers/"));
    const pdfHeads = pdfs.map((f) => readFileSync(join(filesDir, f)).subarray(0, 5).toString());
    check("library_as_files", written.papers > 0 && pdfs.length === written.papers && pdfHeads.every((h) => h === "%PDF-") && pdfs.every((f) => bib.includes(`file = {${f}}`)) && written.files.includes("README.md"), { written: written.files.slice(0, 12), papers: written.papers });
  } finally {
    await s.close();
  }
});
