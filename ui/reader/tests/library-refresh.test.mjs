// One change renews one paper; the lists are asked for only when nothing else can tell.
import assert from "node:assert/strict";
import { test } from "node:test";

import { fits, following } from "../src/library-refresh.ts";

const later = (ms) => new Promise((r) => setTimeout(r, ms));
/** What was started is over: in turns, so that a busy computer changes nothing. */
const settled = async () => {
  for (let i = 0; i < 6; i += 1) await later(10);
};
const paper = (id, more = {}) => ({ id, title: `Paper ${id}`, original_name: `${id}.pdf`, authors: [], tags: [], added_ms: 1, opened_ms: null, ...more });
const HOME = { query: "", collection: null, unfiled: true, tag: null, sort: "title" };

function library(papers, shows = HOME) {
  const l = { shows: { ...shows }, there: papers, listed: [], calls: [], wait: 0 };
  const list = (name, answer) => async () => {
    l.calls.push(name);
    const now = answer();
    await later(l.wait);
    return now;
  };
  l.follow = following(
    {
      shows: () => l.shows,
      papers: list("papers", () => [...l.there]),
      collections: list("collections", () => []),
      tags: list("tags", () => []),
      listed: () => l.listed,
      setPapers: (p) => (l.listed = p),
      setCollections: () => {},
      setTags: () => {},
      seen: () => {},
    },
    10,
  );
  l.tell = (kind, data) => l.follow.told({ kind: `workspace.${kind}`, data });
  l.ids = () => l.listed.map((p) => p.id).join("");
  l.open = async () => {
    await l.follow.all();
    l.calls = [];
  };
  return l;
}

test("one_change_renews_one_paper", async () => {
  const l = library([paper("a"), paper("b"), paper("c")]);
  await l.open();
  const [a, , c] = l.listed;
  l.tell("paper_changed", paper("b", { title: "Zebra" }));
  await settled();
  assert.deepEqual(l.calls, [], "nothing is asked for");
  assert.equal(l.ids(), "acb", "in its new place");
  assert.ok(l.listed[0] === a && l.listed[1] === c, "the others are as they were");
  l.tell("paper_added", paper("d"));
  await settled();
  assert.equal(l.ids(), "acdb");
  l.tell("paper_changed", paper("d", { tags: ["wind"] }));
  await settled();
  assert.deepEqual(l.calls, ["tags"], "a new tag renews the tags alone");
});

test("many_events_are_joined", async () => {
  const l = library([paper("a")], { ...HOME, unfiled: false, collection: "f" });
  await l.open();
  for (let i = 0; i < 50; i++) l.tell("folders_changed", { collections: ["f"], papers: [`p${i}`] });
  await later(40);
  assert.deepEqual(l.calls.sort(), ["collections", "papers"], "once each");
});

test("a_paper_that_no_longer_fits_leaves_the_list", async () => {
  const l = library([paper("a", { tags: ["Wind"] }), paper("b", { tags: ["wind"] })], { ...HOME, tag: "wind" });
  await l.open();
  l.tell("paper_changed", paper("a", { tags: [] }));
  await settled();
  assert.equal(l.ids(), "b");
  l.tell("paper_removed", { paper: "b" });
  l.tell("paper_changed", paper("b", { tags: ["wind"] }));
  await settled();
  assert.equal(l.ids(), "", "a late change does not bring a removed paper back");
  assert.ok(!l.calls.includes("papers"));
});

test("bus_missed_renews_everything", async () => {
  const l = library([paper("a")]);
  await l.open();
  l.there = [paper("a"), paper("b")];
  l.follow.told({ kind: "bus.missed", data: 7 });
  await settled();
  assert.deepEqual(l.calls.sort(), ["collections", "papers", "tags"]);
  assert.equal(l.ids(), "ab");
});

test("a_change_during_a_list_is_not_lost", async () => {
  const l = library([paper("a")]);
  await l.open();
  l.wait = 40;
  const asked = l.follow.papers();
  l.tell("paper_changed", paper("a", { title: "New" }));
  await asked;
  assert.equal(l.listed[0].title, "New", "the answer was older than the event");
});

test("a_paper_in_a_folder_stays_out_of_home", async () => {
  const l = library([paper("a")]);
  await l.open();
  l.tell("paper_changed", paper("b"));
  await settled();
  assert.equal(l.ids(), "a");
  // Back in the library, in the folders it was in: only the engine knows them.
  l.tell("paper_added", paper("b"));
  l.tell("folders_changed", { collections: [], papers: ["b"] });
  await settled();
  assert.equal(l.ids(), "a");
  assert.ok(l.calls.includes("papers"));
});

test("a_paper_brought_back_follows_its_changes_again", async () => {
  // In Home, and in a folder: both ask for the list when a paper comes back with its folders.
  for (const shows of [HOME, { ...HOME, unfiled: false, collection: "f" }, { ...HOME, unfiled: false }]) {
    const l = library([paper("a"), paper("b")], shows);
    await l.open();
    l.tell("paper_removed", { paper: "b" });
    await settled();
    assert.equal(l.ids(), "a");
    // As the engine says it: the paper, then its folders, in one moment.
    l.tell("paper_added", paper("b"));
    l.tell("folders_changed", { collections: [], papers: ["b"] });
    await settled();
    assert.equal(l.ids(), "ab");
    l.tell("paper_changed", paper("b", { air_gapped: true }));
    await settled();
    assert.equal(l.listed[1].air_gapped, true);
  }
  // Events were missed, perhaps the one that brought it back.
  const l = library([paper("a")]);
  await l.open();
  l.tell("paper_removed", { paper: "a" });
  await settled();
  l.follow.told({ kind: "bus.missed", data: 1 });
  await settled();
  l.tell("paper_changed", paper("a", { title: "New" }));
  await settled();
  assert.equal(l.listed[0].title, "New");
});

test("every_small_change_of_a_paper_is_shown", async () => {
  const changes = {
    "kept offline": { air_gapped: true },
    "new title": { title: "Paper z" },
    "new authors": { authors: ["Ada Moe"] },
    "a DOI": { doi: "10.1/x" },
    "its pages": { pages: 12 },
    "looked up": { looked_up_ms: 5, metadata_source: "scholar" },
    "its tags": { tags: ["wind"] },
    "opened": { opened_ms: 9 },
    "another file": { file: { hash: "h2", size: 2 } },
    "known to Zotero": { external: [{ key: "K" }] },
  };
  for (const [what, change] of Object.entries(changes)) {
    const l = library([paper("a")]);
    await l.open();
    const now = paper("a", change);
    l.tell("paper_changed", now);
    await settled();
    assert.deepEqual(l.listed, [now], what);
    assert.ok(!l.calls.includes("papers"), what);
  }
});

test("the_last_opened_come_first_when_the_library_is_shown", async () => {
  const l = library([paper("a")]);
  await l.open();
  l.follow.shown();
  assert.deepEqual(l.calls, [], "another order does not depend on it");
  l.shows.sort = "opened";
  l.there = [paper("b", { opened_ms: 5 }), paper("a")];
  l.follow.shown();
  await settled();
  assert.deepEqual([l.calls, l.ids()], [["papers"], "ba"]);
});

test("a_paper_fits_as_the_engine_finds_it", () => {
  const p = paper("a", { title: "Offshore WIND", authors: ["Ada Moe"], tags: ["Energy"] });
  const find = (query, tag = null) => fits(p, { ...HOME, query, tag });
  assert.ok(find("wind ada") && find("", "energy") && find("a.PDF"));
  assert.ok(!find("wind solar") && !find("wind", "sun"));
});
