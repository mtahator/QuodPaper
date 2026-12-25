// Details of papers are looked up quietly: each paper once, one at a time, only when allowed.
import assert from "node:assert/strict";
import { test } from "node:test";

import { createLookups } from "../src/lookups.ts";

const setup = (papers, fail = () => null) => {
  const s = { asked: [], allowed: true, papers };
  s.lookups = createLookups({
    waiting: async () => s.papers,
    allowed: () => s.allowed,
    one: async (p) => {
      s.asked.push(p);
      const e = fail(p, s);
      if (e) throw e;
    },
  });
  return s;
};

test("every paper is looked up once, and those that come later too", async () => {
  const s = setup(["a", "b"]);
  const first = s.lookups.begin();
  s.papers = ["a", "b", "c"];
  await Promise.all([first, s.lookups.begin()]);
  await s.lookups.begin();
  assert.deepEqual(s.asked, ["a", "b", "c"]);
});

test("nothing is asked when sources are not allowed, and it ends when they are turned off", async () => {
  const off = setup(["a"]);
  off.allowed = false;
  await off.lookups.begin();
  assert.deepEqual(off.asked, []);
  const s = setup(["a", "b"], (_, me) => void (me.allowed = false));
  await s.lookups.begin();
  assert.deepEqual(s.asked, ["a"]);
});

test("sources that ask to wait are left alone, and asked again another time", async () => {
  let wait = true;
  const s = setup(["a", "b"], () => (wait ? { error: { kind: "sources_wait" } } : null));
  await s.lookups.begin();
  assert.deepEqual(s.asked, ["a"]);
  wait = false;
  await s.lookups.begin();
  assert.deepEqual(s.asked, ["a", "a", "b"]);
});

test("sources out of reach are not asked for every paper", async () => {
  const s = setup(["a", "b", "c", "d", "e"], () => new Error("no network"));
  await s.lookups.begin();
  assert.deepEqual(s.asked, ["a", "b", "c"]);
});
