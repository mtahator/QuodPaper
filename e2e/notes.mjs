// End-to-end check of writing notes (docs/design/notes-writing.md) on the real, built app.
//
//   node e2e/notes.mjs <reader.exe> <scratch-dir> <out-dir>
//
// Typed with real key events: a heading, bold words, a link, a list and formulas are formatted
// as they are written, their signs hidden (formulas drawn as MathML); a formula hint shows after a
// backslash inside `$…$` and fills in its places. Numbered items show badges, tasks show boxes a
// click ticks, inline code is a pill and a fenced block is coloured under a header with Copy
// (§6). F1 opens the writing help, which finds and draws commands (§8). Earlier versions are listed by day, opened formatted and restored (§7). Continue (Ctrl+J): without a model it says what
// is missing and writes nothing; with a model (EP_LLM_DIR) the suggestion streams in grey, Esc
// drops it, Tab keeps it with a chip to the paper. A table is drawn as one, and edited by a click on a cell.

import { join } from "node:path";

import { sleep, suite } from "./lib.mjs";
import { standInModel } from "./lib/model.mjs";

await suite("notes", async (t) => {
  const { check } = t;
  const paper = t.paper("arxiv-2111.12066v2.pdf");
  const llm = process.env.EP_LLM_DIR;
  async function open(name) {
    const s = await t.launch({ args: [paper], data: t.dir(name), webview: t.dir(`${name}-webview`) });
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 50 ? true : null`, 30000);
    await s.key("n", { ctrl: true, shift: true });
    await s.until(`document.querySelector(".side.right .notes-editor .cm-content")`, 10000);
    await s.js(`document.querySelector(".side.right .notes-editor .cm-content").focus()`);
    return s;
  }

  const KEYS = { Enter: 13, Tab: 9, Escape: 27, ArrowUp: 38, ArrowDown: 40, End: 35, Home: 36, j: 74 };
  /** A real key press (ctrl: Ctrl held). */
  async function press(s, key, ctrl = false) {
    await s.press(key, key.length === 1 ? `Key${key.toUpperCase()}` : key, KEYS[key], ctrl ? 2 : 0);
  }
  const type = (s, text) => s.send("Input.insertText", { text });
  const editor = `document.querySelector(".side.right .notes-editor")`;
  const doc = (s) => s.js(`(async () => { const call = (command, input) => window.__TAURI_INTERNALS__.invoke("bus_call", { command, input, deadlineMs: null, approved: [] }); const p = (await call("workspace.list_papers", {}))[0]; return (await call("workspace.get_notes", { paper: p.id })).text; })()`);

  // ---- formatting, formulas, hints (no model) ------------------------------------------------------
  delete process.env.EP_LLM_DIR;
  {
    const s = await open("notes-none");
    try {
      for (const line of ["# Reading notes", "The **reward** is $r_t = \\frac{1}{2} \\alpha^2$ here.", "$$\\sum_{i=1}^{n} x_i \\foo$$", "- see [the code](https://example.org)"]) {
        await type(s, line);
        await press(s, "Enter");
      }
      // An empty list item ends the list.
      await press(s, "Enter");
      await type(s, "Last line");
      const drawn = await s.until(`${editor}.querySelectorAll(".cm-math-drawn math").length === 2 ? true : null`, 8000);
      const shown = await s.js(`(() => {
        const e = ${editor};
        const lines = [...e.querySelectorAll(".cm-line")].map((l) => l.textContent);
        return {
          lines,
          frac: !!e.querySelector(".cm-math-drawn mfrac"),
          display: !!e.querySelector(".cm-math-display math[display=block]"),
          unknown: e.querySelector(".cm-math-unknown")?.dataset.tip ?? null,
          bullet: !!e.querySelector(".cm-bullet"),
          link: e.querySelector(".cm-link-words")?.textContent ?? null,
        };
      })()`);
      const l = shown.lines ?? [];
      check("formatted_when_the_line_is_left", !!drawn && l[0] === "Reading notes" && l[1]?.startsWith("The reward is") && !l[1].includes("$") && shown.frac && shown.display && shown.bullet && shown.link === "the code" && l[3] === "• see the code" && l[4] === "Last line" && /Not drawn: \\foo/.test(shown.unknown ?? ""),
        shown,
      );
      // Back on the formula's line: the signs stay hidden (§10).
      await press(s, "Home", true);
      await press(s, "ArrowDown");
      await sleep(300);
      const same = await s.js(`[...${editor}.querySelectorAll(".cm-line")][1].textContent`);
      check("signs_stay_hidden_where_one_writes", !same.includes("$") && !same.includes("**"), { same });
      await s.shot("notes-formatted.png");

      // A hint after a backslash inside a formula; Enter fills it in, its places come after.
      await press(s, "End", true);
      await press(s, "Enter");
      await type(s, "Then $\\fr");
      const hint = await s.until(`(() => { const h = [...document.querySelectorAll(".cm-tooltip-autocomplete li .cm-completionLabel")].map((x) => x.textContent); return h.length ? h.slice(0, 8) : null; })()`, 8000);
      const preview = await s.js(`!!document.querySelector(".cm-tooltip-autocomplete .cm-hint-preview math")`);
      await s.shot("notes-hint.png");
      await press(s, "Enter");
      await type(s, "a");
      await press(s, "Tab");
      await type(s, "b");
      await sleep(1200);
      const text = await doc(s);
      check("formula_hint_fills_its_places", (hint ?? [])[0] === "\\frac" && preview && /Then \$\\frac\{a\}\{b\}/.test(text ?? ""), { hint: hint?.slice(0, 5), preview, text: text?.slice(-40) });

      // Continue without a model: says so, writes nothing.
      const before = await doc(s);
      await press(s, "j", true);
      const says = await s.until(`document.querySelector(".ep-toast span")?.textContent ?? null`, 8000);
      await sleep(500);
      check("continue_without_a_model_says_so", /No language model/.test(says ?? "") && !(await s.js(`!!${editor}.querySelector(".cm-ghost")`)) && (await doc(s)) === before, { says });

      // Lists, tasks and code (notes-writing §6): numbers in badges, tasks as boxes a click ticks,
      // inline code as a pill, a fenced block coloured by its language under a header with Copy.
      await press(s, "End", true);
      await press(s, "Enter");
      await press(s, "Enter");
      for (const step of ["1. First", "Enter", "Second", "Enter", "Enter", "- [ ] Read the paper", "Enter", "Write notes", "Enter", "Enter", "Use `pip install` now.", "Enter", "```python", "Enter", "total = 1 + 2  # sum", "Enter", "```", "Enter", "After code"]) {
        if (step === "Enter") await press(s, "Enter");
        else await type(s, step);
      }
      await sleep(800);
      const lists = await s.js(`(() => {
        const e = ${editor};
        const head = e.querySelector(".cm-code-head");
        return {
          badges: [...e.querySelectorAll(".cm-badge")].map((b) => b.textContent),
          tasks: e.querySelectorAll(".cm-task").length,
          pill: e.querySelector(".cm-inline-code")?.textContent ?? null,
          head: head?.textContent ?? null,
          coloured: [...e.querySelectorAll(".cm-code-line [class*=tok-]")].map((x) => x.className),
          codeLines: e.querySelectorAll(".cm-code-line").length,
        };
      })()`);
      await s.shot("notes-lists-code.png");
      await s.js(`${editor}.querySelector(".cm-task")?.dispatchEvent(new MouseEvent("click", { bubbles: true }))`);
      await sleep(1200);
      const ticked = await doc(s);
      check("lists_tasks_and_code_formatted_and_a_task_ticks", lists.badges.join() === "1,2" && lists.tasks === 2 && lists.pill === "pip install" && /Python/.test(lists.head ?? "") && /Copy/.test(lists.head ?? "") && lists.coloured.some((c) => /tok-number|tok-comment/.test(c)) && lists.codeLines === 3 && /- \[x\] Read the paper/.test(ticked ?? ""), { lists, ticked: ticked?.slice(-140) });

      // Copy sits in the corner of the code: as far from the top as from the side.
      const corner = await s.js(`(() => { const e = ${editor}, b = e.querySelector(".cm-code-copy").getBoundingClientRect(), l = e.querySelector(".cm-code-first").getBoundingClientRect(); return { top: b.top - l.top, side: l.right - b.right, below: l.bottom - b.bottom }; })()`);
      check("copy_sits_in_the_corner_of_the_code", Math.abs(corner.top - corner.side) <= 0.5 && corner.top >= 3 && corner.below >= 3, corner);

      // Tables (§6): drawn, an empty cell in its place; the text right below is no row; a click on
      // a cell writes in it (§10), and Esc leaves the table.
      await press(s, "End", true);
      for (const step of ["Enter", "Enter", "| Model | Size | Error |", "Enter", "|---|---:|---:|", "Enter", "| PINN | | 0.12 |", "Enter", "Below the table"]) {
        if (step === "Enter") await press(s, "Enter");
        else await type(s, step);
      }
      const cells = `[...${editor}.querySelectorAll(".cm-table-drawn tr")].map((r) => [...r.children].map((c) => c.textContent.replaceAll("\u200b", "")))`;
      const table = await s.until(`${cells}.length ? ${cells} : null`, 5000);
      await s.js(`${editor}.querySelectorAll(".cm-table-drawn td")[2]?.dispatchEvent(new MouseEvent("click", { bubbles: true }))`);
      const writes = await s.until(`${editor}.querySelector("td .note-cell .cm-content") ? true : null`, 3000);
      await press(s, "End");
      await type(s, "5");
      await press(s, "Escape");
      const again = await s.until(`${cells}[1]?.[2] === "0.125" && !${editor}.querySelector(".note-cell") ? true : null`, 3000);
      await press(s, "End", true);
      check("a_table_is_drawn_and_a_click_on_a_cell_edits_it", JSON.stringify(table) === JSON.stringify([["Model", "Size", "Error"], ["PINN", "", "0.12"]]) && writes === true && again === true, { table, writes, again });

      // Written with the buttons alone, a table in its cells, a formula in its card (§10).
      const button = (label) => s.js(`(() => { const b = document.querySelector('.notes-bar [aria-label="${label}"]'); b?.click(); return !!b; })()`);
      // What is kept is read, and that is written a moment after the typing.
      await sleep(1200);
      const at0 = (await doc(s)).length;
      await press(s, "Enter");
      await button("Bullets");
      await button("Bold");
      await type(s, "strong");
      await button("Bold");
      await type(s, " point");
      await press(s, "Enter");
      await press(s, "Enter");
      await sleep(1200);
      const byButtons = (await doc(s)).slice(at0);
      check("written_with_buttons_alone", /^\n- \*\*strong\*\* point\n/.test(byButtons), { byButtons });
      await button("Table");
      await s.until(`document.querySelector(".notes-squares") ? true : null`, 3000);
      await s.js(`document.querySelectorAll(".notes-squares span")[7].dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); document.querySelectorAll(".notes-squares span")[7].dispatchEvent(new PointerEvent("pointerenter")); document.querySelector(".notes-squares").click()`);
      await s.until(`${editor}.querySelector(".note-cell .cm-content") ? true : null`, 3000);
      for (const step of ["Model", "Tab", "Error", "Tab", "a|b", "Tab", "0.12", "Tab", "last"]) {
        if (step === "Tab") await press(s, "Tab");
        else await type(s, step);
        await sleep(80);
      }
      await sleep(200);
      const tools = await s.js(`(() => { const r = ${editor}.querySelector(".note-table-tools").getBoundingClientRect(), b = document.querySelector(".side.right .notes-bar").getBoundingClientRect(); return r.bottom <= b.top + 1; })()`);
      await s.shot("notes-table.png");
      await press(s, "Escape");
      await sleep(1200);
      const inCells = (await doc(s)).slice(at0);
      check("the_tools_of_a_table_are_in_sight", tools === true, { tools });
      check("a_table_is_written_in_its_cells", /\| Model \| Error \|\n\|[-| :]+\|\n\| a\\\|b \| 0\.12 \|\n\| last \|/.test(inCells), { inCells });
      await s.js(`${editor}.querySelector(".cm-math-drawn").click()`);
      const card = await s.until(`document.querySelector(".notes-card .notes-formula-text")?.value ?? null`, 3000);
      await s.shot("notes-formula-card.png");
      await type(s, "+z");
      await press(s, "Enter");
      await sleep(1200);
      check("a_formula_is_changed_in_its_card", /\\alpha\^2$/.test(card ?? "") && (await doc(s)).includes("\\alpha^2+z$"), { card });
      // Back to how it was, for what follows.
      for (let i = 0; i < 40 && (await doc(s)).length !== at0; i++) {
        await s.press("z", "KeyZ", 90, 2);
        await sleep(1100);
      }
      await s.js(`${editor}.querySelector(".cm-content").focus()`);
      await press(s, "End", true);

      // Writing help (§8): F1 in the notes opens it; a search finds the table, drawn as a table.
      await press(s, "F1");
      const helpOpen = await s.until(`document.querySelectorAll(".nh-row").length > 15 ? document.querySelectorAll(".nh-row").length : null`, 5000);
      await s.shot("notes-help.png");
      await type(s, "table");
      const helped = await s.until(`(() => { const r = [...document.querySelectorAll(".nh-row")]; return r.length && r.length < 5 ? { rows: r.map((x) => x.querySelector(".nh-name").textContent), drawn: !!document.querySelector(".nh-drawn .rt-table"), focused: document.activeElement?.classList.contains("nh-find") } : null; })()`, 5000);
      await press(s, "Escape");
      const helpClosed = await s.until(`document.querySelector(".nh") ? null : true`, 3000);
      check("writing_help_opens_with_f1_finds_and_draws_examples", helpOpen > 15 && helped?.rows.includes("Table") && helped.drawn && helped.focused && helpClosed === true, { helpOpen, helped });

      // Earlier versions (§7): a minute later more words make a second version; the view lists
      // both under Today as plain words, opens one formatted, and Restore brings it back.
      await sleep(61000);
      await press(s, "End", true);
      await type(s, " and more");
      await sleep(1500);
      await s.js(`document.querySelector(".side.right .notes-actions button[aria-label='Earlier versions']").click()`);
      const rows = await s.until(`(() => { const r = [...document.querySelectorAll(".side.right .nv-row")]; return r.length >= 2 ? { day: document.querySelector(".nv-day-name")?.textContent, count: document.querySelector(".nv-count")?.textContent, rows: r.map((x) => ({ time: x.querySelector(".nv-time")?.textContent, text: x.querySelector(".nv-text")?.textContent, meta: x.querySelector(".nv-meta")?.textContent, current: !!x.querySelector(".nv-current"), height: Math.round(x.getBoundingClientRect().height) })) } : null; })()`, 8000);
      await s.shot("notes-versions.png");
      await s.js(`document.querySelectorAll(".side.right .nv-row")[1].click()`);
      const opened = await s.until(`(() => { const o = document.querySelector(".nv-item.open .nv-preview .rich-text"); return o ? { heading: o.querySelector("[role=heading]")?.textContent ?? null, restore: [...document.querySelectorAll(".nv-item.open .nv-actions button")].map((b) => b.textContent) } : null; })()`, 8000);
      await s.shot("notes-version-open.png");
      const older = await doc(s);
      await s.js(`[...document.querySelectorAll(".nv-item.open .nv-actions button")].find((b) => /Restore/.test(b.textContent)).click()`);
      const back = await s.until(`document.querySelector(".side.right .nv") ? null : document.querySelector(".side.right .notes-editor .cm-content") ? true : null`, 8000);
      await sleep(1200);
      const restored = await doc(s);
      const r0 = rows?.rows ?? [];
      // Tall formulas (§9): lines grow to hold them; neighbouring lines never touch.
      await s.js(`${editor}.querySelector(".cm-content").focus()`);
      await press(s, "End", true);
      for (const line of ["", "the goal: $\\frac 3 3$", "the goal $\\dfrac 3 3$", "plain $x_i$ text", "after"]) {
        if (line) await type(s, line);
        await press(s, "Enter");
      }
      const room = await s.until(`(() => { const ls = [...${editor}.querySelectorAll(".cm-line")]; const i = ls.findIndex((l) => l.textContent.startsWith("the goal:") && l.querySelector("mfrac")); if (i < 0 || !ls[i + 1]?.querySelector("mfrac")) return null; const box = (e) => e.getBoundingClientRect(); const ink = (l) => { const rs = [...l.querySelectorAll("mn, mi, mo")].map(box); return rs.length ? [Math.min(...rs.map((r) => r.top)), Math.max(...rs.map((r) => r.bottom))] : null; }; return { a: ink(ls[i]), b: ink(ls[i + 1]), lineA: [box(ls[i]).top, box(ls[i]).bottom], lineB: [box(ls[i + 1]).top, box(ls[i + 1]).bottom], plain: box(ls[i + 2]).height, text: box(ls[i + 3]).height }; })()`, 5000);
      await s.shot("notes-formulas.png");
      check("tall_formulas_get_room_and_never_touch", room && room.a[1] <= room.b[0] && room.a[0] >= room.lineA[0] - 0.5 && room.a[1] <= room.lineA[1] + 0.5 && room.b[1] <= room.lineB[1] + 0.5 && room.plain < room.lineB[1] - room.lineB[0] && Math.abs(room.plain - room.text) < 6, { room });
      check("earlier_versions_listed_by_day_opened_and_restored",
        rows?.day === "Today" && /^\d+ versions$/.test(rows?.count ?? "") && r0[0]?.current && !r0[1]?.current && /^\d\d:\d\d$/.test(r0[0]?.time ?? "") && r0[0]?.text === "Below the table and more" && r0.at(-1)?.text === "Reading notes" && /characters/.test(r0[0]?.meta ?? "") && /\+\d/.test(r0[0]?.meta ?? "") && r0.every((x) => x.height < 70) &&
          opened?.heading === "Reading notes" && opened.restore.some((b) => /Restore this version/.test(b)) && back === true && older.endsWith(" and more") && !restored.endsWith(" and more"),
        { rows, opened, restored: restored?.slice(-60) },
      );
    } finally {
      await s.close();
    }
  }

  // ---- A model on a server that thinks before its first word ----------------------------------------
  {
    const said = "chooses the action with the highest expected reward.";
    const model = await standInModel({ thinks: 200, answer: () => said });
    const s = await open("notes-thinks");
    try {
      await model.use(s);
      await s.js(`document.querySelector(".side.right .notes-editor .cm-content").focus()`);
      await type(s, "This paper plans with a Markov Decision Process, and the agent ");
      await sleep(1500);
      await press(s, "j", true);
      const done = await s.until(`${editor}.querySelector(".cm-ghost-keys") ? true : null`, 20000);
      const suggested = await s.js(`${editor}.querySelector(".cm-ghost")?.textContent ?? ""`);
      await press(s, "Tab");
      await sleep(1200);
      const kept = await doc(s);
      check("suggest_gives_a_sentence", !!done && suggested.includes("expected reward") && kept.includes("expected reward"), { suggested, kept, rooms: model.asked.map((q) => q.body.max_tokens) });
    } finally {
      await s.close();
      model.close();
    }
  }

  // ---- Continue with a model ------------------------------------------------------------------------
  if (llm) {
    process.env.EP_LLM_DIR = llm;
    const s = await open("notes-model");
    try {
      await type(s, "This paper plans with a Markov Decision Process, and the agent");
      await sleep(1500);
      const t0 = Date.now();
      await press(s, "j", true);
      const waiting = await s.until(`${editor}.querySelector(".cm-ghost") ? true : null`, 2000);
      const first = await s.until(`(${editor}.querySelector(".cm-ghost")?.textContent ?? "").replace(/^✦/, "").replace("Thinking…", "").trim().length > 3 ? true : null`, 120000);
      const firstMs = Date.now() - t0;
      await press(s, "Escape");
      const dropped = (await s.until(`${editor}.querySelector(".cm-ghost") ? null : true`, 2000)) === true;
      const kept0 = await doc(s);
      await press(s, "j", true);
      const done = await s.until(`${editor}.querySelector(".cm-ghost-keys") ? true : null`, 120000);
      const suggested = await s.js(`${editor}.querySelector(".cm-ghost").textContent`);
      await s.shot("notes-continue.png");
      await press(s, "Tab");
      await sleep(1200);
      const kept = await doc(s);
      check("continue_suggests_then_keeps_on_tab", !!waiting && !!first && dropped && !!done && kept0.endsWith("the agent") && kept.length > kept0.length + 10 && /\(loc:\d+\/\d+\)$/.test(kept.trim()), { firstMs, suggested, kept: kept.slice(kept0.length) });
    } finally {
      await s.close();
    }
  }
});
