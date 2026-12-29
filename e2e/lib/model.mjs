// A stand-in for a model on a server: it speaks the chat completions of OpenAI on this computer, says
// what the suite tells it to, and keeps what it was asked.
//
// `thinks`: tokens it uses up before its first word, as a model that thinks does. When a question
// leaves fewer, the answer is empty and ends with `finish_reason: "length"`.

import { createServer } from "node:http";

import { sleep } from "./app.mjs";

const MODEL = "stand-in";

/** A value that fits a JSON schema: the given fields where it has them, else something short. */
export function madeOf(schema, given = {}, root = schema) {
  if (schema.$ref) return madeOf(root.$defs?.[schema.$ref.split("/").at(-1)] ?? {}, given, root);
  if (schema.enum) return Object.values(given).find((v) => schema.enum.includes(v)) ?? schema.enum[0];
  const type = [schema.type].flat().find((x) => x !== "null");
  if (type === "object") return Object.fromEntries(Object.entries(schema.properties ?? {}).map(([k, v]) => [k, k in given ? given[k] : madeOf(v, given, root)]));
  if (type === "array") return [];
  if (type === "boolean") return true;
  if (type === "integer" || type === "number") return schema.minimum ?? 1;
  return "the study";
}

/** The made-up equations of `engines/document/facade/src/trial.rs`: what is printed, by a piece that only it has. */
const PRINTED = [
  ["\\partial u", "\\frac{\\partial u}{\\partial t}+u\\frac{\\partial u}{\\partial x}=\\nu\\frac{\\partial^{2}u}{\\partial x^{2}}"],
  ["\\tilde{\\beta}", "\\hat{\\beta}_{i}=\\sum_{j=1}^{n}w_{ij}y_{j}-\\lambda\\tilde{\\beta}_{i}"],
  ["g_{k}", "E_{k}\\leq\\int_{0}^{1}\\left|f(s)-g_{k}(s)\\right|^{2}ds+\\frac{C}{k^{2}}"],
  ["\\tau", "q(x)=\\frac{1}{\\sqrt{3\\pi}\\tau}\\exp\\left(-\\frac{(x+\\mu)^{3}}{2\\tau^{2}}\\right)"],
];

/**
 * A picture model that reads the made-up equations right. The picture tells it apart; our LaTeX,
 * asked about beside it, says which one it is. `of(ours)` is what it says about other equations;
 * `sets` is how it writes what it reads.
 */
export function readsRight(of = (ours) => ours, sets = (right) => right) {
  const known = new Map();
  return async ({ system, body }) => {
    const parts = body.messages.filter((m) => m.role === "user").flatMap((m) => m.content);
    const picture = parts.find((p) => p.type === "image_url")?.image_url.url;
    if (!picture) return "Hello";
    const ours = /(?:^|\n)Our LaTeX:\n([^]*)/.exec(parts.filter((p) => p.type === "text").map((p) => p.text).join("\n"))?.[1].trim();
    if (ours) known.set(picture, ((made) => (made ? sets(made[1]) : of(ours)))(PRINTED.find(([piece]) => ours.includes(piece))));
    for (let i = 0; i < 100 && !known.has(picture); i++) await sleep(50);
    const right = known.get(picture) ?? "x";
    if (system.startsWith("You copy")) return `\`\`\`latex\n${right}\n\`\`\``;
    if (!ours) return "B";
    return ours === right ? "SAME" : `<<<<\n${ours}\n====\n${right}\n>>>>`;
  };
}

/** Start one. `answer(question)` gives the text of an answer; `question` is `{ system, user, schema, body }`.
 * `context`: how much the model reads at once, as the list of models says it; not said when left out. */
export async function standInModel({ answer = () => "This is what the paper says [1].", thinks = 0, waits = 0, context } = {}) {
  const asked = [];
  const server = createServer((req, res) => {
    let text = "";
    req.on("data", (d) => (text += d));
    req.on("end", async () => {
      if (req.method === "GET") {
        res.writeHead(200, { "content-type": "application/json" });
        return res.end(JSON.stringify({ data: [{ id: MODEL, ...(context ? { context_length: context } : {}) }] }));
      }
      const body = JSON.parse(text || "{}");
      const said = (role) => (body.messages ?? []).filter((m) => m.role === role).map((m) => m.content).join("\n");
      const question = { system: said("system"), user: said("user"), schema: body.response_format?.json_schema?.schema ?? null, body, at: Date.now() };
      asked.push(question);
      if (model.waits) await sleep(model.waits);
      if (model.fails) {
        res.writeHead(model.fails.status, { "content-type": "application/json" });
        return res.end(JSON.stringify({ error: { message: model.fails.message } }));
      }
      res.writeHead(200, { "content-type": "text/event-stream" });
      const send = (o) => res.write(`data: ${JSON.stringify(o)}\n\n`);
      const room = (body.max_tokens ?? body.max_completion_tokens ?? Infinity) - model.thinks;
      const words = room > 0 ? String(await model.answer(question)).split(/(?<=\s)/) : [];
      const fits = words.slice(0, Math.max(0, room));
      for (const w of fits) send({ choices: [{ delta: { content: w } }] });
      send({ choices: [{ delta: {}, finish_reason: room <= 0 || fits.length < words.length ? "length" : "stop" }], usage: { prompt_tokens: 10, completion_tokens: model.thinks + fits.length } });
      res.end("data: [DONE]\n\n");
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const model = {
    asked,
    answer,
    thinks,
    waits,
    /** `{ status, message }`: every question is refused so. */
    fails: null,
    address: `http://127.0.0.1:${server.address().port}`,
    /** Make every task of the app (a session) run on it. */
    async use(s) {
      const added = await s.call("inference.add_server", { kind: "openai", name: "Stand-in", address: model.address });
      if (!added?.id) throw new Error(`the stand-in server was not added: ${JSON.stringify(added)}`);
      await s.call("inference.set_server_models", { id: added.id, models: [MODEL] });
      await s.call("inference.check_server_model", { id: added.id, model: MODEL });
      // It runs on this computer, so it belongs to *Local*. Equations are no choice of it.
      const to = `${added.id}/${MODEL}`;
      await s.call("inference.choose", { runs: "local", chat: [to], routes: Object.fromEntries(["reading", "explain", "digest", "links", "notes", "sorting", "translate"].map((k) => [k, to])) });
      asked.length = 0;
      return added.id;
    },
    close() {
      server.closeAllConnections();
      server.close();
    },
  };
  return model;
}
