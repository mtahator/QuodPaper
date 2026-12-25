import assert from "node:assert/strict";
import { test } from "node:test";

import { LANDED_MS, movement, REST_MS } from "../src/viewer/rest.ts";

/** A clock moved by hand, with its timers. */
function hand() {
  let t = 1000;
  let timers = [];
  const m = movement(() => t, (f, ms) => timers.push({ f, at: t + ms }));
  const pass = (ms) => {
    const end = t + ms;
    for (;;) {
      const [next] = timers.filter((x) => x.at <= end).sort((a, b) => a.at - b.at);
      if (!next) break;
      timers = timers.filter((x) => x !== next);
      t = Math.max(t, next.at);
      next.f();
    }
    t = end;
  };
  return { m, pass };
}

test("side work waits until the paper rests", () => {
  const { m, pass } = hand();
  const done = [];
  m.atRest(() => done.push("before"));
  assert.deepEqual(done, ["before"]);
  for (let i = 0; i < 20; i++) {
    m.moved(40);
    if (i === 0) m.atRest(() => done.push("after"));
    pass(16);
  }
  assert.deepEqual(done, ["before"]);
  pass(REST_MS);
  assert.deepEqual(done, ["before", "after"]);
});

test("side work of a page that is gone is called off", () => {
  const { m, pass } = hand();
  let made = 0;
  m.moved(40);
  m.atRest(() => made++)();
  pass(500);
  assert.equal(made, 0);
});

test("pages fly by only while the paper is thrown, not at a jump or while reading on", () => {
  const { m, pass } = hand();
  let slower = 0;
  m.onSlower(() => slower++);
  m.moved(30_000);
  assert.equal(m.flying(), false);
  pass(500);
  for (let i = 0; i < 20; i++) {
    m.moved(40);
    pass(16);
    assert.equal(m.flying(), false);
  }
  for (let i = 0; i < 10; i++) {
    m.moved(180);
    pass(16);
  }
  assert.equal(m.flying(), true);
  assert.equal(slower, 0);
  pass(LANDED_MS);
  assert.equal(m.flying(), false);
  assert.equal(slower, 1);
});
