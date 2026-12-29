// A made-up service on this computer with several models, each with a fault of its own or none: for
// the states of the models and for showing them. It wants its key, when it has one, and keeps which
// keys it was given.

import { createServer } from "node:http";

/** What a model says in place of an answer; `works` answers. */
export const FAULTS = {
  works: null,
  limit: { status: 429, message: "Rate limit reached, too many requests", after: 120 },
  credit: { status: 402, message: "Insufficient credits" },
  gone: {},
};

/** `models`: `{ name: "works" | "limit" | … }`. `says(question)` is the answer of those that work. */
export async function madeUpService({ key = null, models, port = 0, says = () => "This is what the paper says [1]." }) {
  const service = { key, models, asked: [], keys: [], address: "" };
  const server = createServer((q, r) => {
    let text = "";
    q.on("data", (d) => (text += d));
    q.on("end", async () => {
      const given = q.headers.authorization?.replace(/^Bearer /, "") ?? null;
      service.keys.push(given);
      const say = (status, body, more = {}) => (r.writeHead(status, { "content-type": "application/json", ...more }), r.end(JSON.stringify(body)));
      if (service.key && given !== service.key) return say(401, { error: { message: "Incorrect API key provided" } });
      if (q.method === "GET") return say(200, { data: Object.keys(service.models).map((id) => ({ id })) });
      const body = JSON.parse(text || "{}");
      service.asked.push(body.model);
      const fault = FAULTS[service.models[body.model]];
      // Ends the talk without a word, as a program that stops.
      if (fault && !fault.status) return q.socket.destroy();
      if (fault) return say(fault.status, { error: { message: fault.message } }, fault.after ? { "retry-after": String(fault.after) } : {});
      r.writeHead(200, { "content-type": "text/event-stream" });
      for (const word of String(await says(body)).split(/(?<=\s)/)) r.write(`data: ${JSON.stringify({ choices: [{ delta: { content: word } }] })}\n\n`);
      r.end(`data: ${JSON.stringify({ choices: [{ delta: {}, finish_reason: "stop" }] })}\n\ndata: [DONE]\n\n`);
    });
  });
  await new Promise((done) => server.listen(port, "127.0.0.1", done));
  service.address = `http://127.0.0.1:${server.address().port}`;
  service.close = () => (server.closeAllConnections(), server.close());
  return service;
}
