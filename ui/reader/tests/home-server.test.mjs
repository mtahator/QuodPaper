// A server at home: what is written for its address and ports, and what is said about it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { PROGRAMS, USUAL_PORTS, answering, homeName, join, modelName, readPorts, splitPort, strongKey, whyNone } from "../src/shell/home-server.ts";

test("ports_are_read_as_written", () => {
  assert.deepEqual(readPorts(""), { ports: [] });
  assert.deepEqual(readPorts(" 8080, 5000 ,8080"), { ports: [8080, 5000] });
  assert.deepEqual(readPorts("8080 5000"), { ports: [8080, 5000] });
  assert.deepEqual(readPorts("8000-8010"), { wrong: "ranges" });
  assert.deepEqual(readPorts("80a"), { wrong: "digits" });
  assert.deepEqual(readPorts("0"), { wrong: "range" });
  assert.deepEqual(readPorts("65536"), { wrong: "range" });
  assert.deepEqual(readPorts("1,2,3,4,5,6,7,8,9,10,11"), { wrong: "many" });
});

test("the_port_of_the_address_moves_into_its_field", () => {
  assert.deepEqual(splitPort("192.168.1.20"), { address: "192.168.1.20", port: null });
  assert.deepEqual(splitPort("http://192.168.1.20:5000/v1"), { address: "http://192.168.1.20/v1", port: "5000" });
  assert.deepEqual(splitPort("[fd00::5]:5000"), { address: "[fd00::5]", port: "5000" });
  assert.deepEqual(splitPort("fd00::5"), { address: "fd00::5", port: null });
  assert.deepEqual(join("box:5000/llm/v1", ""), { address: "box/llm/v1", ports: "5000", differ: null });
  assert.deepEqual(join("box:5000", "5000"), { address: "box", ports: "5000", differ: null });
  assert.deepEqual(join("box:5000", "8080"), { address: "box:5000", ports: "8080", differ: "5000" });
  assert.deepEqual(join("box", "8080"), { address: "box", ports: "8080", differ: null });
});

test("what_was_found_is_said_rightly", () => {
  const p = (state, error) => ({ port: 1, address: "", kind: "openai", state, models: [], error });
  assert.equal(answering([p("open"), p("key"), p("other"), p("nothing")]).length, 2);
  assert.equal(whyNone([p("nothing", "cannot connect to box:1 in time"), p("nothing", "connection refused: no program")]), "refused");
  assert.equal(whyNone([p("nothing", "cannot connect to box:1 in time")]), "silent");
  assert.equal(whyNone([p("other")]), "other");
  assert.equal(homeName("Ollama", "http://192.168.1.20:11434"), "Ollama (192.168.1.20)");
  assert.equal(homeName(null, "http://[fd00::5]:5000/v1"), "[fd00::5]");
});

test("a_model_file_is_shown_by_its_name", () => {
  assert.equal(modelName("C:\\models\\small-Q4.gguf"), "small-Q4.gguf");
  assert.equal(modelName("/srv/models/small.gguf"), "small.gguf");
  assert.equal(modelName("Qwen/Qwen3-4B"), "Qwen/Qwen3-4B");
});

test("a_made_key_is_long_and_never_the_same", () => {
  assert.match(strongKey(), /^[0-9a-f]{64}$/);
  assert.notEqual(strongKey(), strongKey());
});

test("the_ports_are_the_engines_and_every_program_has_its_help", () => {
  const engine = readFileSync(new URL("../../../engines/inference/adapters/remote/src/look.rs", import.meta.url), "utf8");
  assert.deepEqual(engine.match(/USUAL: \[u16; 5\] = \[([^\]]+)\]/)[1].split(", ").map(Number), [...USUAL_PORTS]);
  const texts = readFileSync(new URL("../../kit/src/i18n.ts", import.meta.url), "utf8");
  for (const p of PROGRAMS) for (const k of ["open", "key"]) assert.ok(texts.includes(`"home.help.${p.id}.${k}"`), `${p.id}.${k}`);
  for (const k of ["digits", "range", "many", "ranges"]) assert.ok(texts.includes(`"home.port.${k}"`), k);
  for (const k of ["other", "refused", "silent"]) assert.ok(texts.includes(`"home.none.${k}"`), k);
  assert.ok(!/router|firewall off|turn off/i.test([...texts.matchAll(/"home\.help[^\n]+/g)].join("\n")), "never tell people to open it to the internet");
});
