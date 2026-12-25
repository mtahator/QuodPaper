// An update over an older version (docs/design/app-fix-plan-2026-12-25.md, phase 8): a library made
// with the installed old version is whole after the new installer ran over it. Papers, folders, tags,
// notes, marks, bookmarks and chats are read before and after; what was there must still be there
// with the same values. It changes the installed program, so it is for a computer that may be changed
// (a runner), never for one in use.
//
//   node e2e/update.mjs <installed old quodpaper-reader.exe> <scratch-dir> <out-dir> <new setup.exe>

import { spawnSync } from "node:child_process";
import { existsSync, statSync } from "node:fs";
import { dirname, resolve } from "node:path";

import { sleep, suite } from "./lib.mjs";

/** Where `now` lost or changed something of `before`; new fields and new entries are no loss. */
export function lost(before, now, at = "") {
  if (Array.isArray(before)) {
    if (!Array.isArray(now)) return [at];
    return before.flatMap((x, i) => {
      const same = x?.id === undefined ? now[i] : now.find((y) => y?.id === x.id);
      return lost(x, same, `${at}[${i}]`);
    });
  }
  if (before !== null && typeof before === "object") {
    if (now === null || typeof now !== "object") return [at];
    return Object.keys(before).flatMap((k) => lost(before[k], now[k], `${at}.${k}`));
  }
  return before === now || (before === null && now === undefined) ? [] : [`${at}: ${JSON.stringify(before)} is ${JSON.stringify(now)}`];
}

/** Everything a person made, as the app tells it. */
async function made(s) {
  const papers = (await s.call("workspace.list_papers", {})).sort((a, b) => a.id.localeCompare(b.id));
  const each = {};
  for (const p of papers) {
    const n = await s.call("workspace.get_notes", { paper: p.id });
    const { annotations, error } = await s.call("document.annotations", { paper: p.id, file: p.file });
    if (!annotations) throw new Error(`the marks could not be read: ${JSON.stringify(error)}`);
    each[p.id] = { notes: n.text, marks: annotations };
  }
  const chats = [];
  for (const c of await s.call("knowledge.chats", { scope: null })) chats.push(await s.call("knowledge.chat", { id: c.id }));
  // When a paper was last opened changes by opening the app.
  const kept = papers.map(({ opened_ms: _, ...p }) => p);
  return { papers: kept, each, folders: await s.call("workspace.list_collections", null), tags: await s.call("workspace.list_tags", null), chats };
}

async function update(t) {
  const { check } = t;
  const setup = t.args[0] && resolve(t.args[0]);
  if (!setup || !existsSync(setup)) throw new Error("the fourth argument is the new setup.exe");
  delete process.env.EP_LLM_DIR;
  const names = ["product-manual", "poster-research", "report-business"];
  const files = names.map((n) => t.document(`${n}.pdf`));
  let before;

  await t.phase("the old version makes a library", async () => {
    const s = await t.launch({ args: files });
    await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
    const papers = await s.call("workspace.list_papers", {});
    const [a, b] = papers;
    const folder = await s.call("workspace.create_collection", { name: "Kept folder", parent: null });
    const inside = await s.call("workspace.create_collection", { name: "Folder inside", parent: folder.id });
    await s.call("workspace.add_to_collection", { collection: folder.id, papers: [a.id] });
    await s.call("workspace.add_to_collection", { collection: inside.id, papers: [b.id] });
    await s.call("workspace.set_tags", { paper: a.id, tags: ["kept tag", "second"] });
    await s.call("workspace.save_notes", { paper: a.id, text: "# My notes\n\nA thought, a formula $x^2$ and سلام.\n" });
    const quad = [{ x: 72, y: 100 }, { x: 200, y: 100 }, { x: 200, y: 112 }, { x: 72, y: 112 }];
    await s.call("document.annotations_apply", {
      paper: a.id,
      ops: [{ op: "add", annotation: { id: "kept-mark", page: 1, kind: "highlight", rect: { page: 1, x0: 72, y0: 100, x1: 200, y1: 112 }, quads: [{ page: 1, p: quad }], color: "#5fb236", opacity: 1, width: 1, body: "my remark", text: "marked", created_ms: 0, modified_ms: 0 } }],
    });
    // A chat without a model: the passages found are the answer, and the chat is kept.
    await s.key("a", { ctrl: true, shift: true });
    await s.until(`document.querySelector(".chat-panel .chat-ask textarea") ? true : null`, 5000);
    const indexed = async () => {
      const l = await s.call("knowledge.index_status", { scope: null });
      return l?.length >= files.length && l.every((x) => x.passages > 0);
    };
    for (let i = 0; i < 90 && !(await indexed()); i += 1) await sleep(1000);
    await s.js(`document.querySelector(".chat-ask textarea").focus()`);
    await s.send("Input.insertText", { text: "What does this document say about safety?" });
    for (const type of ["rawKeyDown", "keyUp"]) await s.send("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
    for (let i = 0; i < 30 && !(await s.call("knowledge.chats", { scope: null })).some((c) => c.turns > 0); i += 1) await sleep(500);
    await sleep(1500);
    before = await made(s);
    const one = before.each[a.id];
    const counts = { papers: before.papers.length, folders: before.folders.length, tags: before.tags.length, chats: before.chats.length };
    check(
      "the_old_library_holds_everything",
      counts.papers === 3 && counts.folders === 2 && counts.tags === 2 && counts.chats === 1 && one.notes.includes("سلام") && JSON.stringify(one.marks).includes("my remark"),
      { ...counts, notes: one.notes, marks: JSON.stringify(one.marks).slice(0, 600) },
    );
    await s.shot("update-before.png");
  });
  if (!before) return;

  const old = statSync(t.exe);
  // `/D=` is the last argument and takes the folder without quotes.
  const run = spawnSync(setup, ["/S", `/D=${dirname(t.exe)}`], { windowsVerbatimArguments: true, timeout: 180_000 });
  const fresh = statSync(t.exe);
  check("the_setup_replaces_the_program", run.status === 0 && (fresh.size !== old.size || fresh.mtimeMs !== old.mtimeMs), { status: run.status, error: String(run.error ?? ""), before: old.size, after: fresh.size });

  await t.phase("the new version opens it", async () => {
    const s = await t.launch({ quickSetup: true });
    await s.until(`(async () => { const l = await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.list_papers", input: {}, deadlineMs: null, approved: [] }).catch(() => null); return l?.length ? true : null; })()`, 60_000);
    const now = await made(s);
    for (const part of ["papers", "each", "folders", "tags", "chats"]) {
      const gone = lost(before[part], now[part]);
      check(`${part === "each" ? "notes_and_marks" : part}_are_kept`, gone.length === 0, { lost: gone.slice(0, 20) });
    }
    // A second start finds the same.
    await s.shot("update-after.png");
  });
  await t.phase("a second start", async () => {
    const s = await t.launch({ args: [files[0]], quickSetup: true });
    const page = await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
    const gone = lost(before, await made(s));
    check("a_second_start_finds_the_same", page === true && gone.length === 0, { page, lost: gone.slice(0, 20) });
  });
}

// It takes one argument more than a suite and changes an installed program, so a release does not run it.
if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) await suite("update", update);
