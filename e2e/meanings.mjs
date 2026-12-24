// What an abbreviation stands for in a paper (docs/design/meanings-2026-12-23.md): the glossary of the
// Summary sheet says where a meaning is from, and a person can correct it and take that back.
//
//   node e2e/meanings.mjs <reader.exe> <scratch-dir> <out-dir>

import { sleep, suite } from "./lib.mjs";

await suite("meanings", async (t) => {
  const { check } = t;
  delete process.env.EP_LLM_DIR;
  const s = await t.launch({ args: [t.paper("arxiv-2111.12066v2.pdf")] });
  const click = (expr) => s.click(expr, { settle: 200 });
  const withText = (sel, text) => `[...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.textContent.trim().startsWith(${JSON.stringify(text)}))`;
  /** The entry of an abbreviation in the sheet. */
  const entry = (term) => `[...document.querySelectorAll(".glossary-list dt")].find((d) => d.firstChild.textContent.trim() === ${JSON.stringify(term)})?.nextElementSibling`;
  const says = (term) => s.js(`${entry(term)}?.textContent ?? null`);

  await s.until(`document.querySelector(".pane .scroller")`, 30000);
  const paper = await s.js(`(async () => (await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.list_papers", input: {}, deadlineMs: null, approved: [] }))[0])()`);
  await s.call("knowledge.index_paper", { paper: paper.id, force: false });
  await click(`document.querySelector('.topbar [aria-label^="Library"]')`);
  await s.until(`document.querySelector(".library-view")`, 8000);
  await click(withText(".library-nav .nav-item", "All papers"));
  await click(`document.querySelector('.library-tools [aria-label="List"]')`);
  await sleep(400);
  await click(`document.querySelector(".paper-item .row-action")`);
  await click(withText(".ep-menu button", "Summary"));
  await s.until(entry("MPC"), 20000);
  const own = await says("MPC");
  check("the_paper_s_meaning_is_shown", /model predictive control/i.test(own ?? ""), { own });

  await click(`[...${entry("MPC")}.querySelectorAll("button")].find((b) => b.textContent.trim() === "Change")`);
  await s.until(`document.querySelector(".glossary-edit input")`, 3000);
  await s.shot("meanings-edit.png");
  await s.js(`document.querySelector(".glossary-edit input").value = "multi-party computation"`);
  await click(withText(".glossary-edit button", "Save"));
  await s.until(`/multi-party computation/.test(${entry("MPC")}?.textContent ?? "")`, 8000);
  const said = await says("MPC");
  check("a_person_s_meaning_is_shown_as_theirs", /multi-party computation/.test(said ?? "") && /you said/.test(said ?? ""), { said });
  await s.shot("meanings-corrected.png");
  // Asking for the term elsewhere in the app knows it too.
  const usage = await s.call("knowledge.term_usage", { paper: paper.id, term: "MPC" });
  check("other_parts_know_it", (usage?.forms ?? []).includes("multi-party computation"), { forms: usage?.forms });

  await click(`[...${entry("MPC")}.querySelectorAll("button")].find((b) => b.textContent.trim() === "Use the paper's own")`);
  await s.until(`/model predictive control/i.test(${entry("MPC")}?.textContent ?? "")`, 8000);
  const back = await says("MPC");
  check("the_paper_counts_again", /model predictive control/i.test(back ?? "") && !/you said/.test(back ?? ""), { back });

  // Escape leaves the field, not the sheet.
  await click(`[...${entry("MPC")}.querySelectorAll("button")].find((b) => b.textContent.trim() === "Change")`);
  await s.until(`document.querySelector(".glossary-edit input")`, 3000);
  await s.press("Escape", "Escape", 27);
  await sleep(300);
  check("escape_leaves_the_field_only", await s.js(`!document.querySelector(".glossary-edit") && !!document.querySelector(".summary-sheet")`));
  await s.close();
});
