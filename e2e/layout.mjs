// End-to-end check that everything fits (design language §5.4): every part of the interface, at
// the normal and the smallest window, at 90, 100 and 150 % text. Nothing spills out of its box,
// no control is cut off, nothing leaves the window, controls do not touch.
// Then the keys of a dialog (Esc and Tab, wherever the focus went) and what the first-run setup writes.
//
//   node e2e/layout.mjs <reader.exe> <scratch-dir> <out-dir> [1400|1024|800|keys]
//
// The last argument runs one part of it: a width of the window, or the keys and the setup. Each part
// starts its own app, so the four can run at the same time, each with a scratch folder of its own.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { madeOf, standInModel } from "./lib/model.mjs";
import { sleep, suite } from "./lib.mjs";

await suite("layout", async (t) => {
  const { check } = t;
  const [only] = t.args;
  if (only && !["1400", "1024", "800", "keys"].includes(only)) throw new Error(`no such part: ${only}`);
  delete process.env.EP_LLM_DIR;
  // The question for the layout model is one of the parts: there is none.
  delete process.env.EP_MODELS_DIR;
  const papers = [t.document("product-manual.pdf"), t.paper("arxiv-2111.12066v2.pdf")];
  // The Zotero sheet must never reach a Zotero running on this computer: port 1 does not answer.
  process.env.EP_ZOTERO_PORT = "1";
  const llm = join(t.dir("data"), "data", "models", "llm");
  mkdirSync(llm, { recursive: true });
  writeFileSync(join(llm, "A-Model-With-A-Rather-Long-Name-Q4_K_M.part"), Buffer.alloc(3_000_000));
  writeFileSync(join(llm, "A-Model-With-A-Rather-Long-Name-Q4_K_M.link"), "https://example.org/A-Model-With-A-Rather-Long-Name-Q4_K_M.gguf\n9000000");
  const s = only === "keys" ? null : await t.launch({ args: papers });
  const key = async (k, code, vk, modifiers = 0) => {
    for (const type of ["rawKeyDown", "keyUp"]) await s.send("Input.dispatchKeyEvent", { type, key: k, code, windowsVirtualKeyCode: vk, modifiers });
  };
  const escape = () => key("Escape", "Escape", 27);
  const click = (sel, text) => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => ${text ? `x.textContent.trim().startsWith(${JSON.stringify(text)})` : "true"}); e?.click(); return !!e; })()`);
  /** A tool of the top bar or the rail: its own button, or its row in the group it is folded into (§17.21). */
  const tool = async (where, label) => {
    if (await click(`${where} [aria-label^="${label}"]:not([data-fold])`)) return true;
    const row = `(() => { const e = [...document.querySelectorAll(".ep-menu-item")].find((x) => x.querySelector(".ep-menu-label").textContent.startsWith("${label}")); e?.click(); return !!e; })()`;
    for (const group of [...(await s.js(`[...document.querySelectorAll('${where} [data-fold]')].map((e) => '[data-fold="' + e.dataset.fold + '"]')`)), ...(where === ".topbar" ? ['[aria-label="More"]'] : [])]) {
      await click(`${where} ${group}`);
      if (await s.js(row)) return true;
      await escape();
    }
    return false;
  };
  const bar = (label) => tool(".topbar", label);
  /** A writing button of the notes, by its name. */
  const press = (label) => click(`.side.right .notes-bar [aria-label="${label}"]`);
  /** The cursor at the end of the notes, which hold a table with long words. */
  const writing = async () => {
    await has(".side.right .notes-editor .cm-content");
    await s.js(`document.querySelector(".side.right .notes-editor .cm-content").focus()`);
    await key("End", "End", 35, 2);
    if (await s.js(`!!document.querySelector(".side.right .note-table")`)) return;
    await s.send("Input.insertText", { text: "Notes\n\n| A heading of a column with many words | Error | Remark |\n|---|---:|---|\n| WordWithoutAnyPlaceToBreakItAtAll | 0.12 | $x_i$ |\n\n" });
    await has(".side.right .note-table");
  };
  /** Opens group `i` of the folded ones; true too when so many are not folded. */
  const fold = async (where, i) => !(await s.js(`(() => { const e = document.querySelectorAll('${where} [data-fold]')[${i}]; e?.click(); return !!e; })()`)) || has(".ep-menu");
  const has = (sel, ms = 4000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms);
  const gone = (sel) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? null : true`, 3000);
  /** A right-click on the page, as the mouse does it. */
  const rightClick = async () => {
    const at = await s.js(`(() => { const r = document.querySelector(".pane.focused .scroller").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    for (const type of ["mousePressed", "mouseReleased"]) await s.send("Input.dispatchMouseEvent", { type, ...at, button: "right", clickCount: 1 });
  };
  const selectWords = () =>
    s.js(`(() => { const w = [...document.querySelectorAll(".pane.focused .text-layer span[data-page]")].find((e) => { const r = e.getBoundingClientRect(); return r.top > 120 && r.bottom < innerHeight - 60 && r.width > 10; })
        ?? [...document.querySelectorAll(".pane.focused .text-layer span[data-page]")].find((e) => /\\w{4}/.test(e.textContent) && e.getBoundingClientRect().width > 10);
      if (!w) return false; w.scrollIntoView({ block: "nearest" }); const r = document.createRange(); r.selectNodeContents(w); const g = getSelection(); g.removeAllRanges(); g.addRange(r);
      document.querySelector(".pane.focused .scroller").dispatchEvent(new MouseEvent("mouseup", { bubbles: true })); return true; })()`);

  // covers: shell/PaperLimitAsk.tsx, shell/ReadingCostAsk.tsx (their events are played), shell/Work.tsx (e2e/service.mjs), connections/Enhancing.tsx (e2e/enhance.mjs), intel/EquationList.tsx, intel/PickReading.tsx (e2e/enhance-paper.mjs)
  // covers: App.tsx (menus, model question, address, confirm), shell/Settings.tsx, shell/LanguageModels.tsx, shell/Models.tsx (its edit panel for a server: e2e/model-states.mjs), shell/ConnectService.tsx, shell/SetupGuide.tsx, downloads/Downloads.tsx, shell/Print.tsx, shell/Overlays.tsx (palette, shortcuts), shell/FromWeb.tsx
  // covers: shell/BrainMark.tsx, shell/LibraryView.tsx, shell/LibraryFolders.tsx, shell/SortSheet.tsx, shell/AskView.tsx, shell/SummarySheet.tsx, references/CiteSheet.tsx, shell/ZoteroSheet.tsx, shell/MatrixPage.tsx, shell/HighlightsView.tsx, connections/MapView.tsx, shell/ProjectSheet.tsx, intel/AiOutline.tsx, intel/TranslateCard.tsx, shell/SidePanel.tsx, assistant/ExplainCard.tsx, annotations/SelectionBar.tsx, annotations/ToolRail.tsx, annotations/Editor.tsx, annotations/AnnotationLayer.tsx
  // covers: connections/ConnectedPanel.tsx, connections/DiscoverView.tsx, connections/KnowledgePacks.tsx
  // covers: annotations/AnnotationsPanel.tsx, history/HistoryPanel.tsx, intel/Peek.tsx, intel/PinPane.tsx, intel/TableView.tsx, intel/PageLinks.tsx, notes/NotesPanel.tsx, notes/NotesVersions.tsx, notes/NotesHelp.tsx, notes/NotesBar.tsx, notes/NotesCards.tsx, notes/tables.tsx, assistant/ChatPanel.tsx, intel/TermPeek.tsx, intel/MentionPeek.tsx (peek_range), viewer/Viewer.tsx, annotations/MarginNotes.tsx
  /** Parts of the interface: open it (true when it is there), close it. */
  const PARTS = {
    reading: { open: () => has(".pane.focused img.page-canvas") },
    ...Object.fromEntries(
      [0, 1, 2, 3, 4, 5, 6, 7].map((i) => [
        `side_panel_${i}`,
        { open: () => s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); const b = document.querySelectorAll(".side.left .ep-panel button.ep-icon-button")[${i}]; b?.click(); return !!b; })()`) },
      ]),
    ),
    notes: { open: async () => (await bar("Notes"), has(".side.right, aside[aria-label*='otes']")), close: () => bar("Notes") },
    notes_versions: { open: async () => (await bar("Notes"), await click('.side.right .notes-actions [aria-label="Earlier versions"]'), has(".side.right .nv")), close: () => bar("Notes") },
    notes_more: { open: async () => (await bar("Notes"), await writing(), await press("More"), has(".ep-menu")), close: async () => (await escape(), await bar("Notes")) },
    notes_new_table: { open: async () => (await bar("Notes"), await writing(), await press("Table"), has(".notes-squares")), close: async () => (await escape(), await bar("Notes")) },
    notes_formula: { open: async () => (await bar("Notes"), await writing(), await press("Formula"), has(".notes-formula-text")), close: async () => (await escape(), await bar("Notes")) },
    notes_cell: { open: async () => (await bar("Notes"), await writing(), await s.js(`document.querySelectorAll(".side.right .note-table td")[1]?.click()`), has(".side.right .note-cell")), close: async () => (await escape(), await bar("Notes")) },
    notes_help: { open: async () => (await bar("Notes"), await click('.side.right .notes-actions [aria-label="Writing help"]'), has(".ep-dialog .nh")), close: async () => (await escape(), await bar("Notes")) },
    assistant: { open: async () => (await bar("Chat"), has(".chat-panel .chat-ask textarea")), keep: true },
    chat_about: { open: async () => (await click(".chat-head .chat-scope"), has(".chat-panel .chat-about")), close: () => click(".chat-head .chat-scope") },
    chat_list: {
      open: async () => (await click('.chat-head [aria-label^="Chats"]'), has(".chat-list")),
      close: async () => {
        await click('.chat-head [aria-label^="Chats"]');
        await bar("Chat");
      },
    },
    find: { open: async () => (await key("f", "KeyF", 70, 2), has(".find-bar")), close: escape },
    split: { open: async () => (await bar("Split view"), sleep(500), has(".pane")), close: () => bar("Split view") },
    more_menu: { open: async () => (await bar("More"), has(".ep-menu")), close: escape },
    theme_menu: { open: async () => (await bar("Theme"), has(".ep-menu")), close: escape },
    commands: { open: async () => (await key("k", "KeyK", 75, 2), has(".palette")), close: escape },
    selection_bar: { open: async () => (await selectWords(), has(".selection-bar")), close: () => s.js("getSelection().removeAllRanges()") },
    translate_card: {
      open: async () => (await selectWords(), await has(".selection-bar"), await click('.selection-bar [aria-label="Translate to English"]'), has(".translate-card", 6000)),
      close: escape,
    },
    ai_outline: {
      open: async () => (await s.js(`(() => { window.__sideOpened = !document.querySelector(".side.left"); if (window.__sideOpened) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`), await has('.side.left .ep-panel-tabs [aria-label="Contents"]'), await s.js(`document.querySelector('.side.left .ep-panel-tabs [aria-label="Contents"]')?.click()`), await has(".outline-switch [role=radio]"), await click(".outline-switch [role=radio]", "AI outline"), has(".ai-outline", 6000)),
      close: async () => (await click(".outline-switch [role=radio]", "Sections"), s.js(`window.__sideOpened && document.querySelector('.topbar [aria-label^="Side panel"]').click()`)),
    },
    explain: {
      open: async () => {
        await selectWords();
        await has(".selection-bar");
        await click('.selection-bar [aria-label^="Explain"]');
        return has(".explain .ep-card", 8000);
      },
      close: async () => (await escape(), s.js("getSelection().removeAllRanges()")),
    },
    term_usage: {
      open: async () => {
        await selectWords();
        await has(".selection-bar");
        await click('.selection-bar [aria-label^="Where is it used"]');
        return has(".peek .term-usage, .peek .error", 8000);
      },
      close: async () => (await escape(), s.js("getSelection().removeAllRanges()")),
    },
    // A mention's popover; with several things named, the strip of their numbers (peek_range).
    peek_range: {
      open: async () => (await s.js(`(() => { const m = document.querySelector(".pane.focused .mention:not(.citation)"); m?.click(); return !!m; })()`)) && has(".peek .mention-peek", 8000),
      close: escape,
    },
    // A card pinned at the side of the page (plan C4).
    pin_pane: {
      open: async () => {
        const m = await s.js(`(() => { const m = document.querySelector(".pane.focused .mention.citation"); m?.click(); return !!m; })()`);
        if (!m || !(await has(".peek", 8000))) return false;
        await click('.peek [aria-label="Pin"]');
        return has(".pin-pane .pin-card", 8000);
      },
      close: () => click('.pin-pane [aria-label="Unpin"]'),
    },
    page_menu: { open: async () => (await rightClick(), has(".ep-menu")), close: escape },
    settings: { open: async () => (await key(",", "Comma", 188, 2), has(".ep-dialog .settings")), close: escape },
    settings_packs: { open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="packs"]'), has(".settings-page:not([hidden]) .model-list, .settings-page:not([hidden]) section")), close: escape },
    discover: {
      open: async () => (
        await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`),
        await has('.side.left [role="tab"][aria-label^="Connected"]'),
        await click('.side.left [role="tab"][aria-label^="Connected"]'),
        await has(".connected-actions"),
        await click(".connected-actions button", "Discover"),
        has(".discover-dialog .map-canvas")
      ),
      close: escape,
    },
    // A model download an earlier run did not complete, with its buttons; the question before a model is deleted.
    settings_downloads: { open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="llm"]'), await s.js(`document.querySelectorAll(".llm .ai-more").forEach((d) => (d.open = true))`), await has(".settings-page:not([hidden]) .download-actions"), await has(".settings-page:not([hidden]) .model-list > li > .ep-icon-button[aria-label^='Delete ']:not(:disabled)"), await click(".settings-page:not([hidden]) .model-list > li > .ep-icon-button[aria-label^='Delete ']:not(:disabled)"), has(".settings-page:not([hidden]) .llm-delete")), close: escape },
    settings_llm: { open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="llm"]'), await s.js(`document.querySelectorAll(".llm .ai-more").forEach((d) => (d.open = true))`), await has(".settings-page:not([hidden]) .mode-cards"), has(".settings-page:not([hidden]) .gpu-card")), close: escape },
    // Setting up AI: the services, the page of one with its key, and the guide over it.
    settings_edit: { open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="llm"]'), await has(".settings-page:not([hidden]) .ai-card [data-edit]"), await click(".ai-card [data-edit]"), has(".edit-model")), close: async () => (await escape(), await escape()) },
    settings_connect: { open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="llm"]'), await has(".settings-page:not([hidden]) [data-add]"), await click("[data-add]"), has(".settings-page:not([hidden]) .connect-service")), close: escape },
    settings_key: { open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="llm"]'), await has(".settings-page:not([hidden]) [data-add]"), await click("[data-add]"), await has(".connect-service"), await click(".connect-service", "Custom key"), has(".connect-key")), close: escape },
    guide: {
      open: async () => (await key(",", "Comma", 188, 2), await has(".ep-dialog .settings"), await click('.settings-tab[data-page="llm"]'), await has(".settings-page:not([hidden]) [data-add]"), await click(".ai-head button", "Help"), await has(".guide"), await click('.guide-service[data-service="openrouter"]'), has(".guide .connect-how")),
      close: async () => (await escape(), await sleep(150), escape()),
    },
    shortcuts: {
      open: async () => {
        await bar("More");
        await has(".ep-menu");
        await click(".ep-menu button", "Keyboard shortcuts");
        return has(".ep-dialog .keymap");
      },
      close: escape,
    },
    print: { open: async () => (await s.js(`document.querySelector(".pane.focused .scroller").focus()`), await key("p", "KeyP", 80, 2), has(".ep-dialog .print-sheet")), close: escape },
    paper_limit: { open: async () => (await s.js(`window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "bus-event", payload: { kind: "inference.paper_limit", data: { id: "a b", papers: ["a", "b"], limit: 100000 }, at_ms: Date.now() } }).then(() => true)`), has(".ep-dialog .limit-ask")), close: escape },
    reading_cost: { open: async () => (await s.js(`window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "bus-event", payload: { kind: "knowledge.digesting", data: { running: false, full: false, done: 0, total: 0, cost: { papers: 1200, tokens: 30000000, links: true, later: false } }, at_ms: Date.now() } }).then(() => true)`), has(".ep-dialog [data-autofocus]")), close: escape },
    model_question: { open: async () => (await click(".ep-status-item", "Recognise"), has(".ep-dialog")), close: escape },
    address: { open: async () => (await key("O", "KeyO", 79, 10), has(".ep-dialog .prompt-input")), close: escape },
    // Nothing listens there: the reason with its way on (§17.22).
    address_failed: {
      open: async () => {
        await key("O", "KeyO", 79, 10);
        await has(".ep-dialog .prompt-input");
        await s.js(`document.querySelector(".ep-dialog .prompt-input").value = "http://127.0.0.1:9/a-rather-long-name-of-a-paper-without-any-place-to-break-it.pdf"`);
        await click(".ep-dialog .ep-dialog-actions button", "Download");
        return has(".ep-dialog .from-web button", 8000);
      },
      close: escape,
    },
    ...Object.fromEntries([0, 1, 2].flatMap((i) => [[`rail_group_${i}`, { open: () => fold(".tool-rail", i), close: escape }], [`bar_group_${i}`, { open: () => fold(".topbar", i), close: escape }]])),
    zoom_menu: { open: async () => (await click(".topbar .zoom-button"), has(".ep-menu")), close: escape },
    tool_flyout: { open: async () => (await tool(".tool-rail", "Highlight"), has(".tool-flyout")), close: async () => (await escape(), await sleep(150), await escape(), tool(".tool-rail", "Select")) },
    library_list: { open: async () => (await bar("Library"), await has(".library-view"), await click('.library-tools [aria-label="List"]'), has(".paper-item")), keep: true },
    library_selection: { open: async () => (await has(".library-view"), await s.js(`document.querySelector(".paper-check").click()`), has(".library-selection")), close: () => s.js(`[...document.querySelectorAll(".library-selection button")].at(-1).click()`) },
    folder_menu: { open: async () => (await click(".library-nav .nav-item", "All papers"), await sleep(350), await click('.library-nav [aria-label^="Folder "]'), has(".ep-menu")), close: escape },
    move_menu: { open: async () => (await s.js(`document.querySelector(".paper-check").click()`), await click(".library-selection button", "Move to"), has(".ep-menu")), close: async () => (await escape(), s.js(`[...document.querySelectorAll(".library-selection button")].at(-1)?.click()`)) },
    suggested_folders: { open: async () => (await s.js(`document.querySelector(".paper-check").click()`), await click(".library-selection button", "Suggest"), has(".sort-sheet")), close: async () => (await escape(), s.js(`[...document.querySelectorAll(".library-selection button")].at(-1)?.click()`)) },
    ask: { open: async () => (await click(".library-nav .nav-ask"), has(".ask-box")), keep: true },
    ask_results: {
      open: async () => {
        await click(".library-nav .nav-ask");
        await has(".ask-box textarea");
        await s.js(`document.querySelector(".ask-box textarea").focus()`);
        await key("a", "KeyA", 65, 2);
        await s.send("Input.insertText", { text: "table with the recommended settings of the grinder, or a figure of the velocity near the wall" });
        await key("Enter", "Enter", 13);
        return has(".ask-results .ask-place", 8000);
      },
      keep: true,
    },
    paper_summary: {
      open: async () => {
        await has(".ask-paper-head button");
        await click(".ask-paper-head button", "Summary");
        return has(".summary-sheet .summary-section", 8000);
      },
      close: async () => (await escape(), click(".library-nav .nav-item", "All papers")),
    },
    zotero_sheet: {
      open: async () => (await click(".library-bar button", "From Zotero"), has(".ep-dialog .zotero-sheet .zotero-status", 8000)),
      close: escape,
    },
    cite_sheet: {
      open: async () => (await click(".library-main .paper-item .row-action"), await click(".ep-menu [role=menuitem]", "Cite"), has(".ep-dialog .cite-entry", 8000)),
      close: escape,
    },
    project_sheet: {
      open: async () => {
        await s.js(`[...document.querySelectorAll(".paper-item .paper-check")].slice(0, 1).forEach((c) => c.click())`);
        await click(".library-selection button", "Add to project");
        return has(".ep-dialog .project-sheet", 8000);
      },
      close: async () => (await escape(), s.js(`[...document.querySelectorAll(".paper-item .paper-check:checked")].forEach((c) => c.click())`)),
    },
    library_map: {
      open: async () => (await click(".library-nav .nav-map"), has(".map-view .map-canvas", 8000)),
      close: () => click(".library-nav .nav-item", "All papers"),
    },
    highlights_view: {
      open: async () => (await click(".library-nav .nav-highlights"), has(".highlights-view [role=status]", 8000)),
      close: () => click(".library-nav .nav-item", "All papers"),
    },
    matrix_page: {
      open: async () => {
        await s.js(`[...document.querySelectorAll(".paper-item .paper-check")].slice(0, 2).forEach((c) => c.click())`);
        await click(".library-selection button", "Compare in a matrix");
        return has(".matrix-page .matrix-table", 8000);
      },
      close: async () => (await escape(), s.js(`[...document.querySelectorAll(".paper-item .paper-check:checked")].forEach((c) => c.click())`)),
    },
    library_covers: { open: async () => (await click('.library-tools [aria-label="Covers"]'), has(".paper-covers")), close: () => bar("Library") },
  };

  const AUDIT = `(() => {
    const spill = [], cut = [], off = [], touching = [];
    const name = (e) => (e.getAttribute("aria-label") || e.className?.toString?.().split(" ").slice(0, 2).join(".") || e.tagName) + (e.children.length ? "" : ":" + e.textContent.trim().slice(0, 24));
    const boxed = (e) => { const c = getComputedStyle(e); return (c.backgroundColor !== "rgba(0, 0, 0, 0)" && c.backgroundColor !== "transparent") || parseFloat(c.borderRightWidth) > 0; };
    const control = (e) => e.matches("button, select, input, textarea, [role=button]");
    for (const e of document.querySelectorAll("body *")) {
      if (e.closest("svg, .scroller, .ep-sr-only, [aria-hidden=true], option")) continue;
      const r = e.getBoundingClientRect();
      if (r.width < 2 || r.height < 2 || getComputedStyle(e).visibility === "hidden" || getComputedStyle(e).opacity === "0") continue;
      const style = getComputedStyle(e);
      let box = null, scrolls = false, hidden = null;
      if (style.position !== "fixed") for (let a = e.parentElement; a && a !== document.body; a = a.parentElement) {
        const c = getComputedStyle(a);
        if (/(auto|scroll)/.test(c.overflowX) && a.scrollWidth > a.clientWidth + 1 && a.matches(".tab-strip, .scroll-x, table, .table-view *, .matrix-scroll")) { scrolls = true; break; }
        const ar = a.getBoundingClientRect();
        if (!hidden && c.overflowX !== "visible" && (r.right > ar.right + 1.5 || r.left < ar.left - 1.5)) hidden = a;
        if (!box && boxed(a)) box = a;
        if (c.position === "fixed") break;
      }
      if (scrolls) continue;
      if (r.right > innerWidth + 1 || r.left < -1) off.push(name(e) + " " + Math.round(r.left) + ".." + Math.round(r.right));
      if (hidden && control(e)) cut.push(name(e) + " in " + name(hidden));
      if (box && !hidden && style.position !== "absolute") { const b = box.getBoundingClientRect(); if (r.right > b.right + 1.5 || r.left < b.left - 1.5) spill.push(name(e) + " out of " + name(box) + " by " + Math.round(Math.max(r.right - b.right, b.left - r.left))); }
      if (control(e) && e.scrollWidth > e.clientWidth + 2 && style.textOverflow !== "ellipsis" && e.matches("button")) cut.push("text of " + name(e));
      if (style.position === "fixed" && e.matches(".ep-card, .ep-menu, .selection-bar, .palette, .peek, .explain") && (r.top < -1 || r.bottom > innerHeight + 1)) off.push(name(e) + " vertical " + Math.round(r.top) + ".." + Math.round(r.bottom));
    }
    const d = document.querySelector(".ep-dialog");
    if (d) {
      const r = d.getBoundingClientRect();
      if (r.top < 0 || r.bottom > innerHeight) off.push("dialog vertical " + Math.round(r.top) + ".." + Math.round(r.bottom));
      for (const b of d.querySelectorAll(".ep-dialog-actions button")) { const x = b.getBoundingClientRect(); if (x.bottom > r.bottom || x.right > r.right) cut.push("dialog button " + name(b)); }
      const cs = [...d.querySelectorAll(".ep-dialog-body select, .ep-dialog-body button, .ep-dialog-body .model-row")].filter((e) => !e.parentElement.closest(".model-row, table"));
      const rs = cs.map((e) => e.getBoundingClientRect());
      for (let i = 1; i < rs.length; i++) { const gap = rs[i].top - rs[i - 1].bottom; if (gap < 7.5 && rs[i].top > rs[i - 1].top + 4) touching.push(gap.toFixed(1) + " " + name(cs[i - 1]) + " / " + name(cs[i])); }
    }
    const u = (a) => [...new Set(a)].slice(0, 6);
    const panes = document.querySelector(".panes")?.getBoundingClientRect().width ?? null;
    // The window never moves (§17.20): nothing of the page itself can be scrolled, nor pulled past its end.
    const moves = [];
    for (const e of [document.documentElement, document.body, document.querySelector(".app")]) {
      const at = e.scrollTop;
      e.scrollTop = 9999;
      if (e.scrollTop > 0) moves.push(name(e) + " scrolls " + e.scrollTop);
      e.scrollTop = at;
    }
    const page = getComputedStyle(document.documentElement);
    if (page.overflowY !== "hidden" || page.overscrollBehaviorY !== "none") moves.push("page: " + page.overflowY + ", " + page.overscrollBehaviorY);
    // The Library shows only its own tools (§17.20).
    const strange = document.querySelector(".library-view") ? [...document.querySelectorAll('.topbar .viewer-tools, .topbar [aria-label^="Notes"], .topbar [aria-label^="Chat"], .topbar [aria-label^="Find"], .topbar [aria-label^="Split"], .topbar [aria-label^="Side panel"], .tool-rail')].map(name) : [];
    // Every tool is there, folded or not, and nothing has to be scrolled to (§17.21).
    const hidden = [];
    const rail = document.querySelector(".tool-rail"), bar = document.querySelector(".topbar");
    if (rail && rail.scrollHeight > rail.clientHeight + 1) hidden.push("rail scrolls " + (rail.scrollHeight - rail.clientHeight));
    if (rail && rail.querySelectorAll("[data-tool]").length + [...rail.querySelectorAll("[data-fold]")].reduce((n, e) => n + { marks: 4, notes: 2, shapes: 5 }[e.dataset.fold], 0) !== 13) hidden.push("a tool of the rail is missing");
    if (bar && bar.scrollWidth > bar.clientWidth + 1) hidden.push("bar " + (bar.scrollWidth - bar.clientWidth));
    return { hidden, spill: u(spill), cut: u(cut), off: u(off), touching: u(touching), panes, moves, strange };
  })()`;

  if (s) try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 25000);
    await sleep(1500);
    // The longest texts: models with long names, in a folder with a long path; one in the app's own folder, which can be deleted.
    const models = join(t.dir("layout-models"), "a-folder-with-a-long-name-that-cannot-be-broken-anywhere-at-all");
    mkdirSync(models, { recursive: true });
    const text = (t) => Buffer.concat([u64(Buffer.byteLength(t)), Buffer.from(t)]);
    const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; };
    const u64 = (n) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(n)); return b; };
    for (const i of [1, 2, 3]) {
      const pairs = [["general.architecture", "llama"], ["general.name", `A Very Long Model Name Number ${i} Instruct Distilled Long Context Preview`], ["tokenizer.chat_template", "x"]];
      writeFileSync(join(i === 3 ? llm : models, `A_Very_Long_Model_File_Name_${i}-Instruct-Distilled-Long-Context-Preview-Q4_K_M.gguf`), Buffer.concat([Buffer.from("GGUF"), u32(3), u64(0), u64(3), ...pairs.flatMap(([k, v]) => [text(k), u32(8), text(v)])]));
    }
    await s.call("inference.add_folder", { path: models });
    const top = await s.call("workspace.create_collection", { name: "A folder with a rather long name that has to be shortened" });
    await s.call("workspace.create_collection", { name: "Another-long-name-without-any-place-to-break-it-at-all", parent: top?.id });
    for (const [w, h] of [[1400, 950], [1024, 640], [800, 500]].filter(([w]) => !only || only === String(w))) {
      await s.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
      for (const size of ["100", "90", "150"]) {
        await key(",", "Comma", 188, 2);
        await has(".ep-dialog .settings");
        await s.js(`(() => { const e = [...document.querySelectorAll(".settings select")].at(2); e.value = "${size}"; e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
        await escape();
        await sleep(400);
        for (const [name, part] of Object.entries(PARTS)) {
          const id = `${name} ${w}x${h} ${size}%`;
          const there = await part.open();
          check("every_part_opens", there === true, id);
          await sleep(380);
          const m = await s.js(AUDIT);
          check("nothing_spills_out_of_its_box", m.spill?.length === 0, { id, spill: m.spill, error: m.error });
          check("no_control_is_cut_off", m.cut?.length === 0, { id, cut: m.cut });
          check("nothing_leaves_the_window", m.off?.length === 0, { id, off: m.off });
          if (m.panes !== null) check("paper_keeps_room", m.panes >= 319, { id, panes: String(m.panes) });
          check("every_tool_can_be_reached", m.hidden?.length === 0, { id, hidden: m.hidden });
          check("the_window_never_moves", m.moves?.length === 0, { id, moves: m.moves });
          check("the_library_shows_only_its_tools", m.strange?.length === 0, { id, strange: m.strange });
          check("controls_do_not_touch", m.touching?.length === 0, { id, touching: m.touching });
          if (size !== "90" && (w === 800 || (w === 1400 && size === "100"))) await s.shot(`layout-${name}-${w}-${size}.png`);
          await part.close?.();
          if (["settings", "settings_llm", "settings_edit", "settings_connect", "settings_key", "guide", "settings_downloads", "settings_packs", "discover", "notes_help", "shortcuts", "print", "model_question", "paper_limit", "reading_cost", "address", "address_failed", "suggested_folders", "paper_summary"].includes(name)) await gone(".ep-dialog");
          await sleep(120);
        }
      }
    }
  } finally {
    await s.close();
  }

  if (only && only !== "keys") return;

  // The keys of a dialog are its own as long as it is open.
  await t.phase("the keys of a dialog", async () => {
    process.env.EP_KEYSTORE = "memory";
    const model = await standInModel({ waits: 400, answer: ({ schema }) => (schema ? JSON.stringify(madeOf(schema)) : "One method [1].") });
    try {
      const d = await t.launch({ args: papers, data: t.dir("dialog-keys"), webview: t.dir("dialog-keys-webview") });
      await model.use(d);
      // The page asks at its start which model answers.
      await d.js(`location.reload()`);
      await sleep(1500);
      await d.until(`document.querySelector(".topbar") ? true : null`, 20000);
      if (!(await d.js(`!!document.querySelector(".library-view")`))) await d.js(`document.querySelector('.topbar [aria-label^="Library"]').click()`);
      await d.until(`document.querySelector('.library-tools [aria-label="List"]') ? true : null`, 8000);
      await d.js(`document.querySelector('.library-tools [aria-label="List"]').click()`);
      await d.until(`document.querySelectorAll(".paper-item .paper-check").length >= 2 || null`, 8000);
      await d.js(`document.querySelectorAll(".paper-item .paper-check").forEach((c) => c.click())`);
      /** The summary of the n-th paper. */
      const summary = async (n) => {
        await d.js(`document.querySelectorAll(".library-main .paper-item .row-action")[${n}].click()`);
        await d.until(`document.querySelector(".ep-menu") ? true : null`, 3000);
        await d.js(`[...document.querySelectorAll(".ep-menu [role=menuitem]")].find((b) => b.textContent.trim().startsWith("Summary")).click()`);
        return d.until(`document.querySelector(".ep-dialog .summary-sheet") ? true : null`, 8000);
      };
      const focus = `(document.activeElement === document.body ? "nothing" : document.querySelector(".ep-dialog")?.contains(document.activeElement) ? "dialog" : "outside")`;
      /** The button that has the focus goes away, as one does that Stop takes the place of. Summaries are
       * also made in the background, which changes the buttons at any time: so it is taken away here. */
      const lose = async () => {
        const had = await d.js(`(() => { const b = document.querySelector(".ep-dialog-actions button"); b.focus(); const had = document.activeElement === b; b.style.display = "none"; return had; })()`);
        return { had, focus: await d.until(`${focus} === "nothing" ? "nothing" : null`, 3000) };
      };
      await summary(0);
      const first = await lose();
      const places = [];
      for (let i = 0; i < 20; i++) {
        await d.press("Tab", "Tab", 9);
        places.push(await d.js(focus));
      }
      check("tab_stays_in_the_dialog", first.had && first.focus === "nothing" && places.every((p) => p === "dialog"), { first, places: [...new Set(places)] });
      await d.press("Escape", "Escape", 27);
      await d.until(`document.querySelector(".ep-dialog") ? null : true`, 3000);
      await summary(1);
      const second = await lose();
      await d.press("Escape", "Escape", 27);
      const closed = await d.until(`document.querySelector(".ep-dialog") ? null : true`, 3000);
      check("esc_closes_after_the_focused_button_went_away", second.had && second.focus === "nothing" && !!closed, { second, closed });

      // The matrix is a page: Esc goes back to the papers, also after its button has turned into Stop.
      await d.js(`[...document.querySelectorAll(".library-selection button")].find((b) => b.textContent.includes("Compare in a matrix")).click()`);
      await d.until(`document.querySelector(".matrix-page .matrix-table") ? true : null`, 8000);
      await d.click(`document.querySelector(".matrix-fill")`);
      const stops = await d.until(`document.querySelector(".matrix-fill")?.textContent.trim() === "Stop" ? true : null`, 3000);
      await d.press("Escape", "Escape", 27);
      const back = await d.until(`document.querySelector(".matrix-page") ? null : !!document.querySelector(".library-view")`, 3000);
      check("esc_leaves_the_matrix_page", !!stops && back === true, { stops, back });

      // Two dialogs, one over the other; the second time with the focus nowhere.
      const count = `document.querySelectorAll(".ep-dialog").length`;
      const seen = [];
      for (const lost of [false, true]) {
        await d.key(",", { ctrl: true });
        await d.until(`${count} === 1 || null`, 4000);
        await d.press("O", "KeyO", 79, 10);
        const two = await d.until(`${count} === 2 || null`, 4000);
        if (lost) await d.js(`document.activeElement?.blur()`);
        await d.press("Escape", "Escape", 27);
        await sleep(300);
        const left = await d.js(`({ n: ${count}, settings: !!document.querySelector(".ep-dialog .settings") })`);
        await d.press("Escape", "Escape", 27);
        await sleep(300);
        seen.push({ lost, two, left, end: await d.js(count) });
      }
      check("esc_closes_only_the_top_dialog", seen.every((x) => x.two && x.left.n === 1 && x.left.settings && x.end === 0), { seen });
    } finally {
      model.close();
    }
  });

  // The first-run setup: a switch that nobody used writes nothing, one that was used is written.
  await t.phase("what the setup writes", async () => {
    // Allowed here, but nothing is asked for: recorded replies only.
    process.env.EP_SCHOLAR_REPLAY = t.file("fixtures/replay/scholar");
    const d = await t.launch({ setup: true, data: t.dir("setup-writes"), webview: t.dir("setup-writes-webview") });
    const allowed = async () => (await d.call("knowledge.network_setting", null))?.allowed;
    const at = (step) => d.until(`document.querySelector('.setup-body[data-step="${step}"]') ? true : null`, 8000);
    /** Through all pages with Next; `online` uses the switch of the online page. */
    const through = async (online) => {
      const shown = {};
      for (const step of ["welcome", "look", "ai", "pages", "online"]) {
        if (!(await at(step))) throw new Error(`the setup did not come to ${step}`);
        // Nothing is downloaded: the page models are not wanted.
        if (step === "pages") {
          await d.js(`document.querySelectorAll(".setup-switch:checked:not(:disabled)").forEach((x) => x.click())`);
          if (await d.js(`!!document.querySelector(".setup-switch:checked:not(:disabled)")`)) throw new Error("a page model is still chosen");
        }
        if (step === "online") {
          shown.before = await d.js(`document.querySelector(".setup-switch").checked`);
          if (online !== undefined && online !== shown.before) await d.js(`document.querySelector(".setup-switch").click()`);
        }
        // No model is connected: *Not now* goes on without one.
        await d.js(`(document.querySelector(".setup-actions button[data-variant=primary]:not(:disabled)") ?? document.querySelector(".setup-actions button[data-variant=quiet]")).click()`);
      }
      await at("ready");
      await d.js(`document.querySelector(".setup-actions button[data-variant=primary]").click()`);
      await d.until(`document.querySelector(".setup") ? null : true`, 5000);
      return { ...shown, allowed: await allowed() };
    };
    const again = async () => {
      await d.key("k", { ctrl: true });
      await d.until(`document.querySelector(".palette input") ? true : null`, 4000);
      await d.send("Input.insertText", { text: "Run setup again" });
      await sleep(200);
      await d.press("Enter", "Enter", 13);
    };
    // Switched on elsewhere while the setup is open: the setup does not know of it.
    await at("welcome");
    await d.call("knowledge.set_network", { allowed: true, air_gapped: false });
    const untouched = await through();
    check("the_setup_keeps_what_was_not_touched", untouched.allowed === true, untouched);
    // The window learns at its start what was changed behind it.
    await d.js(`location.reload()`);
    await sleep(1500);
    await d.until(`document.querySelector(".topbar") ? true : null`, 20000);
    await again();
    const off = await through(false);
    await again();
    const on = await through(true);
    check("the_setup_writes_what_was_chosen", off.allowed === false && on.allowed === true, { off, on });
  });
});
