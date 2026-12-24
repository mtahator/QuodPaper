// End-to-end check of what only the macOS app has (docs/design/macos-2026-12-24.md §5), on a Mac:
//
//   node e2e/macos.mjs <QuodPaper.app>/Contents/MacOS/quodpaper-reader <scratch-dir> <out-dir>
//
// The app must be built with the feature `test-port`. With EP_LLM_DIR (a folder with one GGUF model)
// a model is loaded and asked too, and is gone when the app is killed.

import { execFileSync } from "node:child_process";
import { resolve } from "node:path";

import { sleep, suite } from "./lib.mjs";

const run = (program, ...args) => execFileSync(program, args, { encoding: "utf8" });

await suite("macos", async (t) => {
  const { check } = t;
  const [one, two] = [t.paper("arxiv-2111.12066v2.pdf"), t.paper("plos-pone-0232683.pdf")];
  const tabs = `document.querySelectorAll(".tab").length`;

  await t.phase("window", async () => {
    const s = await t.launch({ args: [one] });
    check("opens_a_paper", (await s.until(`${tabs} === 1 && document.querySelectorAll(".pane.focused .text-layer span").length > 100`, 30000)) !== null);
    const tips = await s.js(`[...document.querySelectorAll("[data-tip]")].map((e) => e.dataset.tip).join(" | ")`);
    check("shortcuts_are_shown_as_on_a_mac", /⌘/.test(tips) && !/Ctrl/.test(tips), { tips });

    // The clipboard: a text, and a picture that comes after the click (as in ui/kit clipboard.ts).
    await s.js(`navigator.clipboard.writeText("quod erat")`);
    check("text_is_copied", run("/usr/bin/pbpaste") === "quod erat", { got: run("/usr/bin/pbpaste") });
    const wrote = await s.js(`(async () => { const c = document.createElement("canvas"); c.width = c.height = 8; c.getContext("2d").fillRect(0, 0, 8, 8);
      const later = new Promise((r) => setTimeout(() => c.toBlob(r), 1500)); await navigator.clipboard.write([new ClipboardItem({ "image/png": later })]); return true; })()`);
    const info = run("/usr/bin/osascript", "-e", "clipboard info");
    check("a_picture_is_copied", wrote === true && /PNG/i.test(info), { wrote, info });

    // Finder gives files to the app that runs.
    const app = resolve(t.exe, "../../..");
    if (app.endsWith(".app")) {
      run("/usr/bin/open", "-a", app, two);
      check("a_paper_opened_from_finder", (await s.until(`${tabs} === 2`, 20000)) !== null, { tabs: await s.js(tabs) });
    } else check("a_paper_opened_from_finder", false, "start the program inside QuodPaper.app");

    await s.shot("macos-window.png");
    // Real keys: Cmd+W closes a tab, not the window; Cmd+F finds.
    const before = await s.js(tabs);
    await s.press("f", "KeyF", 70, 2);
    check("cmd_f_finds", (await s.until(`document.activeElement?.tagName === "INPUT" ? true : null`, 5000)) !== null, { at: await s.js(`document.activeElement?.outerHTML.slice(0, 200)`) });
    await s.press("Escape", "Escape", 27);
    await s.press("w", "KeyW", 87, 2);
    check("cmd_w_closes_a_tab", (await s.until(`${tabs} === ${before} - 1`, 5000)) !== null, { before, after: await s.js(tabs) });

    // Cmd+P, Print: the system's print sheet comes up over the window (nothing is sent), and the app
    // goes on.
    const sheet = `document.querySelector('.ep-dialog[aria-label="Print"]')`;
    await s.press("p", "KeyP", 80, 2);
    const asked = await s.until(`${sheet} ? true : null`, 5000);
    await s.js(`[...document.querySelectorAll(".ep-dialog button")].find((b) => b.textContent.trim() === "Print").click()`);
    const given = await s.until(`${sheet} ? null : true`, 10000);
    const why = await s.js(`${sheet}?.querySelector(".error")?.textContent ?? null`);
    await sleep(3000);
    await s.shot("macos-print.png");
    check("print_sheet", asked !== null && given !== null && (await s.js("1 + 1")) === 2, { asked, given, why });
  });

  await t.phase("model", async () => {
    if (!process.env.EP_LLM_DIR) return;
    const s = await t.launch({ args: [one], data: t.dir("model") });
    const loaded = await s.call("inference.load", {});
    check("a_local_model_loads", !!loaded && !loaded.error && !!loaded.model, loaded);
    const servers = () => {
      try {
        return run("/usr/bin/pgrep", "-x", "llama-server").trim().split("\n");
      } catch {
        return [];
      }
    };
    check("its_server_runs", servers().length > 0, servers());
    // However the app ends, the model does not stay in memory.
    s.app.kill("SIGKILL");
    let left = servers();
    for (let i = 0; i < 40 && left.length; i++) {
      await sleep(250);
      left = servers();
    }
    check("the_model_ends_with_a_killed_app", left.length === 0, left);
  });
});
