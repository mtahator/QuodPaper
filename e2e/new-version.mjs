// End-to-end check of new versions (docs/design/updates-2026-12-26.md), with a stand-in for GitHub.
//
//   node e2e/new-version.mjs <installed quodpaper-reader.exe> <scratch-dir> <out-dir> [<setup.exe>]
//
// A newer version is said once, in a corner; Later puts it off; About tells which version this is and
// what is new; a package that is not signed by the right key is refused and nothing changes. With a
// setup, *Update* really runs it: only on a computer whose installed app may change (a runner).

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";

import { sleep, suite } from "./lib.mjs";

const NOTES = "Faster and calmer.\n\n## What is better\n\n- **Updates in one press.** The app tells you.\n- Smaller things.\n\n## Downloads\n\nChoose your system.";
const EXT = { win32: "x64-setup.exe", linux: "amd64.AppImage", darwin: "aarch64.dmg" }[process.platform];
/** Whether the app can replace itself where it stands (`package` in the host's `system` module). */
const replaces = (exe) => (process.platform === "win32" ? existsSync(join(dirname(exe), "uninstall.exe")) : false);
const packageOf = (version) => `QuodPaper_${version}_${EXT}`;

/** GitHub's list of versions and their files, and what was asked of it. */
async function github() {
  const asked = [];
  const state = { releases: [], files: {} };
  const server = createServer((q, r) => {
    asked.push(q.url);
    const file = state.files[q.url.slice(1)];
    if (q.url === "/releases") return r.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(state.releases));
    return file ? r.writeHead(200).end(file) : r.writeHead(404).end();
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const at = `http://127.0.0.1:${server.address().port}`;
  /** Publish a version with these files. */
  const publish = (version, files = {}) => {
    state.files = files;
    const assets = Object.entries(files).map(([name, f]) => ({ name, browser_download_url: `${at}/${name}`, size: f.length }));
    state.releases = [{ tag_name: `v${version}-alpha`, draft: false, prerelease: true, html_url: "https://github.com/mtahator/QuodPaper/releases", body: NOTES, assets }];
  };
  return { asked, publish, address: `${at}/releases`, close: () => (server.closeAllConnections(), server.close()) };
}

/** A key of this run, and `tauri signer`, which a release signs with too. */
function signer(t) {
  const [folder, host] = [t.dir("key"), join(t.root, "hosts/reader")];
  mkdirSync(folder, { recursive: true });
  const tauri = (args) => {
    const cli = join(host, "node_modules/@tauri-apps/cli/tauri.js");
    const run = spawnSync(process.execPath, [cli, "signer", ...args], { cwd: host, encoding: "utf8" });
    if (run.status !== 0) throw new Error(`tauri signer: ${run.stderr || run.stdout}`);
  };
  const key = join(folder, "k");
  tauri(["generate", "--ci", "-p", "", "-w", key]);
  return {
    key: readFileSync(`${key}.pub`, "utf8"),
    sign(name, content) {
      const file = join(folder, name);
      writeFileSync(file, content);
      tauri(["sign", "-f", key, "-p", "", file]);
      return readFileSync(`${file}.sig`);
    },
  };
}

await suite("new-version", async (t) => {
  const { check } = t;
  process.env.EP_KEYSTORE = "memory";
  const web = await github();
  const own = signer(t);
  process.env.EP_UPDATE_URL = web.address;
  process.env.EP_UPDATE_KEY = own.key;
  const NOTICE = ".update-notice";
  const hands = (s) => ({
    has: (sel, ms = 12_000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false),
    says: (sel) => s.js(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? null`),
    press: (sel, text) => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(`${sel} button`)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`),
    about: async () => {
      await s.key(",", { ctrl: true });
      await s.until(`document.querySelector('[data-page="about"]') ? true : null`, 5000);
      await s.js(`document.querySelector('[data-page="about"]').click()`);
    },
  });
  try {
    await t.phase("a newer version is said once", async () => {
      // Signed by another key, so it is offered and then refused.
      const name = packageOf("9.9.9");
      const theirs = signer({ ...t, dir: () => t.dir("other-key") });
      web.publish("9.9.9", { [name]: Buffer.from("not an update"), [`${name}.sig`]: theirs.sign(name, "not an update") });
      const s = await t.launch();
      const { has, says, press, about } = hands(s);
      const came = await has(NOTICE);
      const card = await s.js(`({ text: document.querySelector("${NOTICE}")?.innerText, buttons: [...document.querySelectorAll("${NOTICE} button")].map((b) => b.textContent.trim()), focus: !!document.activeElement?.closest("${NOTICE}") })`);
      await s.shot("new-version-1-notice.png");
      check("a_new_version_is_said_without_taking_the_focus", came === true && card.text.includes("QuodPaper 9.9.9 is ready") && card.buttons.join() === `${replaces(t.exe) ? "Update" : "Open the download page"},What's new,Later` && !card.focus, card);
      // Nothing but the list was asked, and it is in the network log.
      const log = await s.call("knowledge.network_log", { limit: 50 }).catch((e) => String(e));
      check("only_the_list_was_asked", web.asked.join() === "/releases" && JSON.stringify(log).includes('"update"'), { asked: [...web.asked], log: JSON.stringify(log).slice(0, 400) });

      if (replaces(t.exe)) {
        const before = statSync(t.exe);
        await press(NOTICE, "Update");
        const refused = await s.until(`document.querySelector("${NOTICE} .update-problem")?.textContent ?? null`, 20_000).catch(() => null);
        await s.shot("new-version-2-refused.png");
        const buttons = await s.js(`[...document.querySelectorAll("${NOTICE} button")].map((b) => b.textContent.trim())`);
        check("a_package_of_another_key_is_refused", /not signed/.test(refused ?? "") && buttons.includes("Open the download page") && statSync(t.exe).mtimeMs === before.mtimeMs, { refused, buttons });
      }

      await press(NOTICE, "What's new");
      await has(".about-new .about-notes");
      const news = await says(".about-new");
      const product = await says(".about-product");
      await s.shot("new-version-3-about.png");
      check("about_tells_this_version_and_what_is_new", /Version \d+\.\d+\.\d+/.test(product ?? "") && news.includes("Updates in one press") && !news.includes("Choose your system"), { product, news });
      const pages = await s.js(`document.querySelectorAll(".about-links button").length`);
      check("about_leads_to_the_project", pages === 6, { pages });
      await s.press("Escape", "Escape", 27);
    });

    await t.phase("later puts it off", async () => {
      // A new window looks again only the next day: the day is taken away here.
      const s = await t.launch({ quickSetup: true });
      const { has, press } = hands(s);
      await sleep(7000);
      const sameDay = await s.js(`!!document.querySelector("${NOTICE}")`);
      const asked = web.asked.filter((x) => x === "/releases").length;
      const nextDay = async () => {
        await s.js(`localStorage.setItem("ep.updates-looked", "0"), location.reload()`);
        await sleep(500);
      };
      await nextDay();
      const again = await has(NOTICE);
      await press(NOTICE, "Later");
      await sleep(200);
      const gone = await s.js(`!document.querySelector("${NOTICE}")`);
      await nextDay();
      await sleep(8000);
      const quiet = await s.js(`!document.querySelector("${NOTICE}")`);
      check("it_looks_once_a_day_and_later_is_kept", !sameDay && asked === 1 && again === true && gone && quiet, { sameDay, asked, again, gone, quiet });
      web.publish("9.9.10");
      await nextDay();
      const newer = await has(NOTICE);
      const text = await s.js(`document.querySelector("${NOTICE}")?.innerText ?? ""`);
      await s.shot("new-version-4-page-only.png");
      check("a_version_without_a_package_leads_to_its_page", newer === true && text.includes("9.9.10") && text.includes("Open the download page") && !/^Update$/m.test(text), { text });
    });

    await t.phase("nothing newer, nobody there, switched off", async () => {
      web.publish("0.0.1");
      const s = await t.launch({ quickSetup: true });
      const { has, press, about } = hands(s);
      await about();
      await has(".about-check");
      await press(".about-check", "Check for updates");
      const current = await has(".about-current");
      await s.shot("new-version-5-current.png");
      check("the_newest_version_is_said_so", current === true, {});
      await s.js(`document.querySelector(".about-updates input[type=checkbox]").click(), localStorage.setItem("ep.updates-looked", "0")`);
      const count = web.asked.length;
      await s.js(`location.reload()`);
      await sleep(8000);
      check("switched_off_it_asks_nothing", web.asked.length === count, { asked: web.asked.slice(count) });
      web.close();
      await about();
      await has(".about-check");
      await press(".about-check", "Check for updates");
      const why = await s.until(`document.querySelector(".about-updates .update-problem")?.textContent ?? null`, 25_000).catch(() => null);
      check("no_answer_is_said_in_words", /did not answer/.test(why ?? ""), { why });
    });
  } finally {
    web.close();
  }
  if (t.args[0]) await reallyUpdates(t, own);
});

/** *Update* with the real setup of this build under a higher number: the program is replaced and
 * starts again by itself, and the library is whole. */
async function reallyUpdates(t, own) {
  const { check } = t;
  const setup = readFileSync(resolve(t.args[0]));
  const name = packageOf("9.9.9");
  const web = await github();
  web.publish("9.9.9", { [name]: setup, [`${name}.sig`]: own.sign(name, setup) });
  process.env.EP_UPDATE_URL = web.address;
  const [data, webview] = [t.dir("real-data"), t.dir("real-webview")];
  const running = () => spawnSync("powershell", ["-NoProfile", "-Command", "(Get-Process quodpaper-reader -ErrorAction SilentlyContinue).Id -join ','"], { encoding: "utf8" }).stdout.trim();
  try {
    await t.phase("update in one press", async () => {
      const s = await t.launch({ args: [t.document("product-manual.pdf")], data, webview });
      await s.until(`document.querySelector(".pane.focused img.page-canvas") ? true : null`, 30_000);
      const [paper] = await s.call("workspace.list_papers", {});
      await s.call("workspace.save_notes", { paper: paper.id, text: "Kept over the update.\n" });
      const [was, old] = [running(), statSync(t.exe).mtimeMs];
      await s.until(`document.querySelector(".update-notice") ? true : null`, 15_000);
      await s.js(`[...document.querySelectorAll(".update-notice button")].find((b) => b.textContent.includes("Update")).click()`);
      let now = was;
      for (let i = 0; i < 120 && (!now || now === was); i += 1) {
        await sleep(1000);
        now = running();
      }
      // The setup still writes its last things when it has started the app.
      await sleep(3000);
      const fresh = statSync(t.exe).mtimeMs;
      check("one_press_replaces_the_program_and_starts_it", !!now && now !== was && existsSync(join(dirname(t.exe), "uninstall.exe")), { was, now, old, fresh });
      spawnSync("taskkill", ["/IM", "quodpaper-reader.exe", "/F"]);
      await sleep(1500);
      const again = await t.launch({ data, webview: t.dir("real-webview-2"), quickSetup: true });
      const papers = await again.until(`(async () => { const l = await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "workspace.list_papers", input: {}, deadlineMs: null, approved: [] }).catch(() => null); return l?.length ? l : null; })()`, 30_000);
      const notes = await again.call("workspace.get_notes", { paper: paper.id });
      check("the_library_is_whole_after_it", papers.length === 1 && papers[0].id === paper.id && notes.text === "Kept over the update.\n", { papers: papers.length, notes });
    });
  } finally {
    web.close();
  }
}
