// End-to-end check of a model server on another computer at home (docs/design/home-server.md, 1c).
//
//   EP_TEST_HOME_IP=<private address of this computer> node e2e/home.mjs <reader.exe> <scratch> <out>
//
// Stand-ins for Ollama, LM Studio, llama.cpp and vLLM listen on that address. Choose one that no other
// computer reaches, such as that of a host-only adapter; without one nothing is checked.
// With EP_LLAMA_SERVER and EP_HOME_MODEL (a small GGUF) a real llama-server is connected as well.

import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { createServer, request } from "node:http";
import { join } from "node:path";

import { sleep, suite } from "./lib.mjs";
import { freePort } from "./lib/app.mjs";

const IP = process.env.EP_TEST_HOME_IP;

/** One program as it answers on the network; `key` null: it asks for none. */
async function program(is, { key = null, port = 0, moved = null } = {}) {
  const asked = [];
  const p = { is, key, asked, port: 0, down: false };
  const model = { ollama: "home-model:4b", lmstudio: "home-model", llama: "/srv/models/home-model-Q4.gguf", vllm: "maker/home-model" }[is];
  const owner = { ollama: "library", lmstudio: "organization_owner", llama: "llamacpp", vllm: "vllm" }[is];
  const server = createServer((q, r) => {
    let text = "";
    q.on("data", (d) => (text += d));
    q.on("end", () => {
      const path = q.url.split("?")[0];
      const body = text ? JSON.parse(text) : null;
      asked.push({ path, key: q.headers.authorization ?? null, body });
      const say = (status, b) => (r.writeHead(status, { "content-type": "application/json" }), r.end(JSON.stringify(b)));
      if (moved) return r.writeHead(307, { location: moved + q.url }), r.end();
      const free = { llama: ["/health", "/v1/models"], vllm: ["/health", "/version"] }[is] ?? [];
      if (p.key && !free.includes(path) && q.headers.authorization !== `Bearer ${p.key}`) return say(401, { error: { message: "Invalid API Key" } });
      if (path === "/v1/models") return say(200, { object: "list", data: [{ id: model, owned_by: owner }] });
      if (path === "/health" && is === "llama") return say(200, { status: "ok" });
      if (path === "/version" && is === "vllm") return say(200, { version: "0.9.0" });
      if (path === "/props" && is === "llama") return say(200, { default_generation_settings: { n_ctx: 8192 } });
      if (is === "ollama" && path === "/api/version") return say(200, { version: "0.9.0" });
      if (is === "ollama" && path === "/api/tags") return say(200, { models: [{ name: model }] });
      if (is === "ollama" && path === "/api/ps") return say(200, { models: [{ name: model, model, context_length: 8192 }] });
      if (path !== "/v1/chat/completions") return say(404, { error: { message: "not found" } });
      r.writeHead(200, { "content-type": "text/event-stream" });
      r.end(`data: ${JSON.stringify({ choices: [{ delta: { content: "The home server answers." }, finish_reason: "stop" }] })}\n\ndata: [DONE]\n\n`);
    });
  });
  await new Promise((done, failed) => server.on("error", failed).listen(port, IP, done));
  p.port = server.address().port;
  p.keys = () => asked.map((a) => a.key).filter(Boolean);
  p.close = () => (server.closeAllConnections(), server.close());
  return p;
}

/** A real llama-server on this computer alone, and a way to it at the home address. */
async function realLlama(key) {
  const own = await freePort();
  const child = spawn(process.env.EP_LLAMA_SERVER, ["-m", process.env.EP_HOME_MODEL, "--host", "127.0.0.1", "--port", String(own), "--api-key", key, "-c", "4096", "-ngl", "0", "-t", "4"], { stdio: "ignore", windowsHide: true });
  const way = createServer((q, r) => {
    const u = request({ host: "127.0.0.1", port: own, path: q.url, method: q.method, headers: { ...q.headers, host: `127.0.0.1:${own}` } }, (a) => (r.writeHead(a.statusCode, a.headers), a.pipe(r)));
    u.on("error", () => r.destroy());
    q.pipe(u);
  });
  await new Promise((done, failed) => way.on("error", failed).listen(0, IP, done));
  for (let i = 0; i < 240 && !(await fetch(`http://127.0.0.1:${own}/health`).catch(() => null))?.ok; i++) await sleep(500);
  return { port: way.address().port, close: () => (child.kill(), way.closeAllConnections(), way.close()) };
}

/** Every file under a folder that holds this text. */
const holds = (dir, text) =>
  readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((f) => f.isFile())
    .map((f) => join(f.parentPath, f.name))
    .filter((f) => {
      try {
        return readFileSync(f).includes(text);
      } catch {
        return false; // held open by the app
      }
    });

if (!IP) {
  console.log("skipped: EP_TEST_HOME_IP is not set");
  process.exit(0);
}

await suite("home", async (t) => {
  const { check, report } = t;
  process.env.EP_KEYSTORE = "memory";
  delete process.env.EP_LLM_DIR;
  process.env.EP_MODELS_DIR = t.dir("no-models");
  const KEY = `home-${randomUUID()}`;
  const NEXT = `home-${randomUUID()}`;
  const started = [];
  const start = async (...a) => (started.push(await program(...a)), started.at(-1));
  const data = t.dir("data");
  const s = await t.launch({ data, args: [t.paper("arxiv-2111.12066v2.pdf")] });
  const has = (sel, ms = 8000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false);
  const text = (sel, ms = 15000) => s.until(`document.querySelector(${JSON.stringify(sel)})?.textContent || null`, ms).catch(() => null);
  const click = (sel, words = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(words)})); e?.click(); return !!e; })()`);
  const type = (sel, words) => s.js(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(words)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  const value = (sel) => s.js(`document.querySelector(${JSON.stringify(sel)})?.value ?? null`);
  const state = () => s.call("inference.models", null);
  const F = (name) => `.connect [data-field="${name}"]`;
  const next = () => click(".connect button[type=submit]");
  /** To the fields of *Home server*. */
  const home = async () => {
    await s.press("Escape", "Escape", 27);
    await sleep(200);
    await s.key(",", { ctrl: true });
    await click('.settings-tab[data-page="llm"]');
    await has(".settings-page:not([hidden]) [data-add]");
    await click("[data-add]");
    await has(".connect-service");
    await click('.connect-service[data-way="home"]');
    return has(F("port"));
  };
  const trust = () => s.js(`(() => { const e = document.querySelector('${F("trust")}'); if (!e.checked) e.click(); })()`);
  const connected = async () => {
    await next();
    return has('.connect[data-stage="done"]', 20000);
  };
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 15 ? true : null`, 25000);
    const ollama = await start("ollama");
    const llama = await start("llama", { key: KEY });
    const lmstudio = await start("lmstudio", { key: KEY });
    const vllm = await start("vllm", { key: KEY });

    // ---- the yes to the network ------------------------------------------------------------------
    await home();
    await type(F("address"), `${IP}:${ollama.port}`);
    const moved = { address: await value(F("address")), port: await value(F("port")) };
    check("a_port_in_the_address_moves_into_its_field", moved.address === IP && moved.port === String(ollama.port), moved);
    const shut = await s.js(`document.querySelector(".connect button[type=submit]").disabled`);
    check("nothing_is_asked_before_the_yes", shut && ollama.asked.length === 0, { shut, asked: ollama.asked.length });
    await s.shot("home-1-fields.png");

    // ---- ports -----------------------------------------------------------------------------------
    await trust();
    await type(F("port"), "8000-8010");
    await next();
    const range = await text("#home-port-wrong");
    await type(F("port"), "99999");
    await next();
    const large = await s.until(`/65535/.test(document.querySelector("#home-port-wrong")?.textContent) || null`, 5000).catch(() => false);
    check("a_wrong_port_is_said_at_its_field", /by itself/.test(range ?? "") && large, { range, large });
    const closed = await freePort();
    await type(F("port"), String(closed));
    await next();
    const none = await text(".connect .connect-trouble", 20000);
    const focus = await s.js(`document.activeElement?.dataset.field`);
    await s.shot("home-2-none.png");
    check("what_was_tried_is_named_and_the_port_field_is_next", none?.includes(String(closed)) && focus === "port", { none, focus });
    await type(F("address"), `${IP}:${ollama.port}`);
    const differ = await text(".home-differ");
    await click(".home-differ button", String(ollama.port));
    const chosen = { address: await value(F("address")), port: await value(F("port")) };
    check("two_ports_that_differ_are_asked_about", differ?.includes(String(closed)) && chosen.address === IP && chosen.port === String(ollama.port), { differ, chosen });

    // ---- several programs ------------------------------------------------------------------------
    await type(F("port"), `${closed}, ${ollama.port}, ${llama.port}, ${lmstudio.port}, ${vllm.port}`);
    await next();
    await has(".home-several .connect-service", 20000);
    const several = await s.js(`[...document.querySelectorAll(".home-several .connect-service")].map((e) => e.textContent)`);
    await s.shot("home-3-several.png");
    check("each_program_is_named_and_the_person_picks", several.length === 4 && /Ollama/.test(several[0]) && /llama\.cpp/.test(several[1]) && /vLLM/.test(several[3]), { several });
    check("no_key_is_sent_while_looking", [ollama, llama, lmstudio, vllm].every((p) => p.keys().length === 0));

    // ---- a program without a key -----------------------------------------------------------------
    await click(`.home-several [data-port="${ollama.port}"]`);
    await has('.connect[data-stage="model"] .connect-model', 15000);
    const open = await text(".connect .connect-note[role=status]");
    await s.shot("home-4-open.png");
    check("a_server_without_a_key_says_who_can_use_it", /Everyone on this network/.test(open ?? ""), { open });
    check("ollama_is_connected", await connected());

    // ---- each program with no, a wrong and the right key -----------------------------------------
    for (const p of [llama, lmstudio, vllm]) {
      await home();
      await type(F("address"), IP);
      await type(F("port"), String(p.port));
      await trust();
      await next();
      const asks = await s.until(`/asks for a key/.test(document.querySelector(".connect-key")?.textContent) || null`, 15000).catch(() => false);
      const kept = { address: await value(F("address")), port: await value(F("port")), focus: await s.js(`document.activeElement?.dataset.field`) };
      await type(F("key"), "wrong-key");
      await next();
      // llama-server lists its models to everyone: the key is tried with the model.
      await s.until(`document.querySelector('.connect[data-stage="model"] .connect-model') || document.querySelector(".connect .connect-trouble") ? true : null`, 15000).catch(() => null);
      if (await s.js(`!!document.querySelector('.connect[data-stage="model"]')`)) await next();
      const wrong = await text(".connect .connect-trouble strong", 20000);
      const back = await s.until(`document.querySelector('.connect[data-stage="key"] ${'[data-field="port"]'}')?.value || null`, 5000).catch(() => null);
      await type(F("key"), KEY);
      await next();
      await has('.connect[data-stage="model"] .connect-model', 15000);
      const shown = await text(".connect-model span");
      const done = await connected();
      check(`${p.is}_asks_for_its_key_and_takes_the_right_one`, asks && kept.port === String(p.port) && kept.focus === "key" && /key/i.test(wrong ?? "") && back === String(p.port) && done && p.keys().includes(`Bearer ${KEY}`), { asks, kept, wrong, back, done });
      if (p === llama) check("a_model_file_is_shown_by_its_name", shown === "home-model-Q4.gguf", { shown });
    }
    const servers = (await state()).servers;
    check("each_is_a_server_of_its_own_at_home", servers.length === 4 && servers.every((x) => x.at_home && !x.on_this_computer), servers.map((x) => ({ name: x.name, at_home: x.at_home })));
    await s.shot("home-5-connected.png");

    // ---- a renewed key and another port, without connecting again ----------------------------------
    const at = servers.findIndex((x) => x.address.includes(`:${vllm.port}`));
    vllm.key = NEXT;
    const again = await start("vllm", { key: NEXT });
    await s.press("Escape", "Escape", 27);
    await s.key(",", { ctrl: true });
    await click('.settings-tab[data-page="llm"]');
    await s.js(`(document.querySelector('.ai-more[data-more="more"]').open = true)`);
    await has(".server-row");
    const rows = await s.js(`document.querySelectorAll(".server-row").length`);
    const edit = async () => {
      await s.js(`document.querySelectorAll('.server-row [aria-label^="Edit "]')[${at}].click()`);
      return has('.edit-model [data-field="port"]');
    };
    const E = (rest) => `.edit-model ${rest}`;
    await edit();
    await type(E('[data-field="port"]'), String(again.port));
    await s.until(`document.querySelector(${JSON.stringify(E('[data-field="key"]'))}) ? true : null`, 5000).catch(() => null);
    const moves = await s.js(`({ says: document.querySelector(".edit-key").textContent, shut: document.querySelector(".edit-model [type=submit]").disabled })`);
    await s.shot("home-6-key-moves.png");
    const before = again.keys().length;
    await type(E('[data-field="key"]'), "not-the-key");
    await click(E("[type=submit]"));
    const bad = await text(E(".connect-trouble"), 15000);
    const held = (await state()).servers[at].address;
    await type(E('[data-field="key"]'), NEXT);
    await click(E("[type=submit]"));
    await s.until(`document.querySelector(".edit-model") ? null : true`, 15000).catch(() => null);
    const now = (await state()).servers[at];
    const checked = await s.call("inference.check_server_model", { id: now.id, model: now.models[0] });
    check("a_kept_key_does_not_go_to_a_new_place", rows === 4 && /not sent there/.test(moves.says) && moves.shut && before === 0 && !again.keys().includes(`Bearer ${KEY}`), { rows, moves, before });
    check("a_new_key_that_is_not_taken_changes_nothing", !!bad && held.includes(`:${vllm.port}`), { bad, held });
    check("the_port_and_the_key_are_changed_and_the_models_stay", now.address.includes(`:${again.port}`) && now.models.length === 1 && checked.checks?.[now.models[0]]?.ok === true, { now, checked: checked.checks });

    // ---- a redirect takes no key along -----------------------------------------------------------
    const trap = await start("vllm", {});
    const bent = await start("vllm", { moved: `http://${IP}:${trap.port}` });
    const via = await s.call("inference.add_server", { kind: "openai", name: "bent", address: `http://${IP}:${bent.port}`, key: KEY, trusted: true, overlay: false });
    const answer = await s.call("inference.server_models", { id: via.id }).then((r) => r, (e) => String(e?.message ?? JSON.stringify(e)));
    check("a_redirect_gets_no_key", trap.keys().length === 0, { answer, trap: trap.asked.length });
    await s.call("inference.remove_server", { id: via.id });

    // ---- used, and cut off -------------------------------------------------------------------------
    const last = started.find((p) => p.is === "ollama");
    const id = servers.find((x) => x.address.includes(`:${last.port}`)).id;
    await s.call("inference.choose", { runs: "local", routes: { chat: `${id}/home-model:4b` } });
    last.asked.length = 0;
    const paper = (await s.call("workspace.list_papers", { offset: 0, sort: "added" }))[0].id;
    /** Ask in the chat as a reader does; the last answer, or what stands there instead. */
    const ask = async (q, ms) => {
      await s.press("Escape", "Escape", 27);
      await sleep(300);
      if (!(await s.js(`!!document.querySelector(".chat-ask textarea")`))) await s.key("a", { ctrl: true, shift: true });
      await has(".chat-ask textarea");
      await s.until(`(async () => { const l = await window.__TAURI_INTERNALS__.invoke("bus_call", { command: "knowledge.index_status", input: { scope: null }, deadlineMs: null, approved: [] }); return l?.some((x) => x.passages > 5) || null; })()`, 60000);
      const turns = await s.js(`document.querySelectorAll(".chat-turn .chat-answer").length`);
      await s.js(`document.querySelector(".chat-ask textarea").focus()`);
      await s.send("Input.insertText", { text: q });
      await s.press("Enter", "Enter", 13);
      return s.until(`(() => { if (document.querySelector(".chat-panel .spinner") || document.querySelector(".chat-ask .chat-send.stop")) return null; const a = [...document.querySelectorAll(".chat-turn .chat-answer")]; return a.length > ${turns} && a.at(-1).textContent.trim() ? a.at(-1).textContent : null; })()`, ms).catch(() => null);
    };
    const talks = () => last.asked.filter((a) => a.path === "/v1/chat/completions").length;
    const said = await ask("What does the model predict?", 60000);
    const asked = talks();
    await s.shot("home-7-answered.png");
    await s.call("workspace.set_air_gap", { paper, on: true });
    const kept = await ask("And what is it compared with?", 20000);
    await s.shot("home-8-kept-offline.png");
    check("the_home_server_answers_and_never_what_is_kept_offline", !!said && asked > 0 && talks() === asked, { said: said?.slice(0, 200), kept: kept?.slice(0, 200), asked, after: talks() });
    await s.call("workspace.set_air_gap", { paper, on: false });

    // ---- a real llama-server ---------------------------------------------------------------------
    if (process.env.EP_LLAMA_SERVER && process.env.EP_HOME_MODEL) {
      const own = `home-${randomUUID()}`;
      const real = await realLlama(own);
      started.push(real);
      await home();
      await type(F("address"), IP);
      await type(F("port"), String(real.port));
      await trust();
      await next();
      const asks = await s.until(`/llama\\.cpp.*asks for a key/.test(document.querySelector(".connect-key")?.textContent) || null`, 20000).catch(() => false);
      await type(F("key"), own);
      await next();
      await has('.connect[data-stage="model"] .connect-model', 20000);
      await next();
      const done = await has('.connect[data-stage="done"]', 180000);
      await s.shot("home-9-real.png");
      const it = (await state()).servers.at(-1);
      await s.call("inference.choose", { runs: "local", routes: { chat: `${it.id}/${it.models[0]}` } });
      const talked = await ask("What is this paper about?", 600000);
      await s.shot("home-9-real-answer.png");
      check("a_real_llama_server_answers", asks && done && it.checks?.[it.models[0]]?.ok === true && !!talked, { asks, done, checks: it.checks, said: talked?.slice(0, 300) });
    }

    // ---- narrow, large text, both themes -----------------------------------------------------------
    const spills = [];
    for (const theme of ["Light", "Dark"]) {
      await s.press("Escape", "Escape", 27);
      await s.send("Emulation.clearDeviceMetricsOverride", {});
      await sleep(200);
      await s.theme(theme);
      for (const w of [1400, 800]) {
        await s.send("Emulation.setDeviceMetricsOverride", { width: w, height: 700, deviceScaleFactor: 1, mobile: false });
        await home();
        await s.js(`document.querySelector(".home-help").open = true`);
        await sleep(300);
        const bad = await s.js(`(() => { const box = document.querySelector(".connect").getBoundingClientRect(); return [...document.querySelectorAll(".connect *")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.right > box.right + 1; }).slice(0, 3).map((e) => e.className || e.tagName); })()`);
        if (bad.length) spills.push({ theme, w, bad });
        await s.shot(`home-fits-${theme.toLowerCase()}-${w}.png`);
      }
    }
    check("the_fields_fit_in_a_narrow_window_and_both_themes", spills.length === 0, { spills });
    await s.send("Emulation.clearDeviceMetricsOverride", {});
    await sleep(500);
    const found = [KEY, NEXT, "wrong-key"].flatMap((k) => holds(data, k));
    check("no_key_is_in_a_file_of_the_app", found.length === 0, { found });
    report.programs = started.length;
  } finally {
    for (const p of started) p.close();
  }
});
