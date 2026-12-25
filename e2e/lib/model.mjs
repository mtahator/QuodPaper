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

/** Start one. `answer(question)` gives the text of an answer; `question` is `{ system, user, schema, body }`. */
export async function standInModel({ answer = () => "This is what the paper says [1].", thinks = 0, waits = 0 } = {}) {
  const asked = [];
  const server = createServer((req, res) => {
    let text = "";
    req.on("data", (d) => (text += d));
    req.on("end", async () => {
      if (req.method === "GET") {
        res.writeHead(200, { "content-type": "application/json" });
        return res.end(JSON.stringify({ data: [{ id: MODEL }] }));
      }
      const body = JSON.parse(text || "{}");
      const said = (role) => (body.messages ?? []).filter((m) => m.role === role).map((m) => m.content).join("\n");
      const question = { system: said("system"), user: said("user"), schema: body.response_format?.json_schema?.schema ?? null, body, at: Date.now() };
      asked.push(question);
      if (model.waits) await sleep(model.waits);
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
    address: `http://127.0.0.1:${server.address().port}`,
    /** Make every task of the app (a session) run on it. */
    async use(s) {
      const added = await s.call("inference.add_server", { kind: "openai", name: "Stand-in", address: model.address });
      if (!added?.id) throw new Error(`the stand-in server was not added: ${JSON.stringify(added)}`);
      await s.call("inference.set_server_models", { id: added.id, models: [MODEL] });
      await s.call("inference.check_server_model", { id: added.id, model: MODEL });
      await s.call("inference.choose", { runs: "api" });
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
