// End-to-end check of setting up AI as a person who never did it (docs/design/first-run-setup.md,
// *Connecting a service*).
//
//   node e2e/connect.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The first-run setup and Settings connect a stand-in service with the same three steps: a wrong key is
// said in plain words, a model that does not answer is not used, leaving half-way keeps nothing, and a
// button that says "Set up AI" opens the AI model page.

import { createServer } from "node:http";

import { sleep, suite } from "./lib.mjs";

const KEY = "sk-e2e-right-key";
const MODELS = ["text-embedding-one", "writer-large", "writer-broken"];

/** A service that wants its key, lists its models and has one that does not answer. */
async function service() {
  const server = createServer((q, r) => {
    let text = "";
    q.on("data", (d) => (text += d));
    q.on("end", () => {
      const say = (status, body) => (r.writeHead(status, { "content-type": "application/json" }), r.end(JSON.stringify(body)));
      if (q.headers.authorization !== `Bearer ${KEY}`) return say(401, { error: { message: "Incorrect API key provided" } });
      if (q.method === "GET") return say(200, { data: MODELS.map((id) => ({ id })) });
      if (JSON.parse(text).model !== "writer-large") return say(429, { error: { message: "You exceeded your current quota" } });
      r.writeHead(200, { "content-type": "text/event-stream" });
      r.end(`data: ${JSON.stringify({ choices: [{ delta: { content: "Hello" }, finish_reason: "stop" }] })}\n\ndata: [DONE]\n\n`);
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { address: `http://127.0.0.1:${server.address().port}/v1`, close: () => (server.closeAllConnections(), server.close()) };
}

await suite("connect", async (t) => {
  const { check } = t;
  process.env.EP_KEYSTORE = "memory";
  const api = await service();
  const s = await t.launch({ setup: true });
  const has = (sel, ms = 8000) => s.until(`document.querySelector(${JSON.stringify(sel)}) ? true : null`, ms).catch(() => false);
  const click = (sel, text = "") => s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`);
  const type = (field, text) => s.js(`(() => { const e = document.querySelector('.connect [data-field="${field}"]'); e.value = ${JSON.stringify(text)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
  const trouble = () => s.until(`document.querySelector(".connect .connect-trouble strong")?.textContent ?? null`, 15000).catch(() => null);
  const state = () => s.call("inference.models", null);
  /** From the service to the list of its models. */
  const toModels = async () => {
    await has(".connect-service");
    await click('.connect-service[data-service="compatible"]');
    await has('.connect [data-field="address"]');
    await type("address", api.address);
    await type("key", KEY);
    await click(".connect button[type=submit]");
    return has('.connect[data-stage="model"] .connect-model', 15000);
  };
  const model = (name) => s.js(`document.querySelector('.connect-model input[value="${name}"]').click()`);
  try {
    // The setup, with a wrong key first.
    for (const step of ["welcome", "look"]) {
      await has(`.setup-body[data-step="${step}"]`);
      await click(".setup-actions button[data-variant=primary]");
    }
    await has('.setup-body[data-step="ai"]');
    await click(".setup-option-head", "Connect a service");
    await has(".connect-service");
    await s.shot("connect-1-service.png");
    const services = await s.js(`[...document.querySelectorAll(".connect-service")].map((e) => e.dataset.service)`);
    check("the_services_are_one_press_each", services.join() === "openai,anthropic,ollama,compatible", { services });
    await click('.connect-service[data-service="openai"]');
    await has(".connect-key");
    await sleep(100);
    const ready = await s.js(`({ focus: document.activeElement?.dataset.field ?? null, steps: document.querySelectorAll(".connect-how").length, address: document.querySelector('.connect [data-field="address"]').value, next: document.querySelector(".connect button[type=submit]").disabled })`);
    check("the_key_step_is_one_field", ready.focus === "key" && ready.steps === 0 && ready.address === "https://api.openai.com/v1" && ready.next === true, ready);
    await s.shot("connect-2-key.png");
    // How to get a key is behind Help, for every service alike; the key typed so far stays.
    await type("key", "sk-half");
    await click(".connect-actions button", "Help");
    await has(".guide");
    const help = await s.js(`({ all: [...document.querySelectorAll(".guide-service")].map((e) => e.dataset.service), open: document.querySelectorAll(".connect-how").length, ringed: !!document.activeElement?.closest(".guide-service") })`);
    await s.shot("connect-2-help.png");
    const pages = [];
    for (const id of help.all) {
      await click(`.guide-service[data-service="${id}"]`);
      await sleep(60);
      pages.push(await s.js(`(document.querySelectorAll(".connect-how li").length >= 3) && (document.querySelector(".connect-how small")?.textContent ?? "")`));
    }
    await click('.guide-service[data-service="anthropic"]');
    const onTop = await s.js(`(() => { const r = document.querySelector(".connect-how button").getBoundingClientRect(); return !!document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest(".guide"); })()`);
    await s.shot("connect-2-help-open.png");
    await s.press("Escape", "Escape", 27);
    await sleep(150);
    const closed = await s.js(`({ guide: !!document.querySelector(".guide"), key: document.querySelector('.connect [data-field="key"]')?.value ?? null })`);
    check("help_shows_every_service_alike", onTop === true && help.open === 0 && !help.ringed && help.all.length === 6 && pages.slice(0, 5).every((x) => /^https:/.test(x)) && pages[5] === "" && !closed.guide && closed.key === "sk-half", { help, pages, onTop, closed });
    await click(".connect-actions button", "Back");
    await has(".connect-service");
    await click('.connect-service[data-service="compatible"]');
    await has('.connect [data-field="address"]');
    await type("address", api.address);
    await type("key", "sk-wrong");
    await click(".connect button[type=submit]");
    const wrong = await trouble();
    await s.shot("connect-3-wrong-key.png");
    const kept = await state();
    check("a_wrong_key_is_said_in_plain_words", /The key was not accepted/.test(wrong ?? "") && (kept.servers ?? []).length === 0, { wrong, servers: kept.servers?.length });
    await type("key", KEY);
    await click(".connect button[type=submit]");
    const listed = await has('.connect[data-stage="model"] .connect-model', 15000);
    const list = await s.js(`[...document.querySelectorAll(".connect-model span:first-of-type")].map((e) => e.textContent)`);
    check("the_models_come_from_the_service", listed === true && list.join() === "writer-broken,writer-large,text-embedding-one", { list });
    await model("writer-broken");
    await click(".connect button[type=submit]");
    const credit = await trouble();
    const before = await state();
    check("a_model_that_does_not_answer_is_not_used", /no credit left/.test(credit ?? "") && before.runs !== "api", { credit, runs: before.runs });
    await model("writer-large");
    await s.shot("connect-4-model.png");
    await click(".connect button[type=submit]");
    const done = await has('.connect[data-stage="done"]', 15000);
    await s.shot("connect-5-done.png");
    const after = await state();
    const id = after.servers?.[0]?.id;
    const routes = Object.values(after.routes ?? {});
    check("the_setup_gives_all_work_to_the_service", done === true && after.runs === "api" && after.servers?.length === 1 && routes.length === 8 && routes.every((r) => r === `${id}/writer-large`) && !JSON.stringify(after).includes(KEY), { runs: after.runs, servers: after.servers?.length, routes });
    await click(".setup-skip");
    await s.until(`document.querySelector(".setup") ? null : true`, 5000);

    // Settings opens at the AI model, says what answers, and connects with the same steps.
    await s.key(",", { ctrl: true });
    await has(".settings");
    const now = await s.until(`document.querySelector('.settings-page:not([hidden]) .ai-now[data-now="server"]')?.textContent ?? null`, 8000).catch(() => null);
    await s.shot("connect-6-settings.png");
    check("settings_say_what_answers", /writer-large/.test(now ?? ""), { now });
    await click(".ai-now button", "Connect a service");
    const again = await toModels();
    await s.shot("connect-7-settings-model.png");
    const half = (await state()).servers?.length;
    await click('.settings-tab[data-page="assistant"]');
    await s.press("Escape", "Escape", 27);
    await s.until(`document.querySelector(".settings") ? null : true`, 5000);
    let left;
    for (let i = 0; i < 20 && (left = await state()).servers.length > 1; i++) await sleep(150);
    check("leaving_half_way_keeps_nothing", again === true && half === 2 && left.servers.length === 1 && left.runs === "api", { half, left: left.servers.length });

    // The guide lies over Settings, and Esc closes it alone.
    await s.key(",", { ctrl: true });
    await click('.settings-tab[data-page="llm"]');
    await click(".ai-now button", "Help");
    const guide = await has(".guide");
    await s.shot("connect-8-guide.png");
    await s.press("Escape", "Escape", 27);
    await sleep(200);
    const under = await s.js(`({ guide: !!document.querySelector(".guide"), settings: !!document.querySelector(".settings") })`);
    check("the_guide_closes_alone", guide === true && !under.guide && under.settings, under);

    // The other way: a model for this computer, without the rest of the setup.
    await click(".ai-now button", "Download a model");
    const offer = await has('.setup-body[data-step="ai"] .setup-llm', 10000);
    const steps = await s.js(`document.querySelectorAll(".setup-step").length`);
    await s.shot("connect-9-download.png");
    check("a_model_is_downloaded_without_the_whole_setup", offer === true && steps === 2, { offer, steps });
    await click(".setup-skip");
  } finally {
    api.close();
    await s.close();
  }
});
