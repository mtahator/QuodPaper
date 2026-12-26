// New versions: when the app looks, when it says so, and what it shows of the release notes.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

import { DAY, LATER, changes, due, isLater, notesOf, problemOf, tells } from "../src/updates/schedule.ts";

const NOW = 1_800_000_000_000;

test("it_looks_at_most_once_a_day", () => {
  assert.ok(due(0, NOW), "never looked");
  assert.ok(!due(NOW - DAY + 1, NOW));
  assert.ok(due(NOW - DAY, NOW));
  assert.ok(due(NOW + DAY, NOW), "a clock that was set back does not stop it for ever");
});

test("later_is_kept_for_that_version_only", () => {
  const later = { version: "0.3.0", until: NOW + LATER };
  assert.ok(tells("0.3.0", null, NOW));
  assert.ok(!tells("0.3.0", later, NOW + DAY));
  assert.ok(tells("0.3.1", later, NOW + DAY));
  assert.ok(tells("0.3.0", later, NOW + LATER));
  assert.ok(isLater(null) && isLater(later));
  for (const bad of ["0.3.0", {}, { version: 3, until: 1 }, undefined]) assert.ok(!isLater(bad));
});

test("the_notes_are_shown_without_how_to_install", () => {
  const notes = "Better.\n\n## What is better\n\n- A\n\n## Downloads\n\n| a |\n\n## Install on a Mac\n\nx";
  assert.equal(changes(notes), "Better.\n\n## What is better\n\n- A");
  assert.equal(changes("## New\n\nDownloads are faster"), "## New\n\nDownloads are faster");
  assert.equal(changes(""), "");
});

test("this_version_finds_its_own_notes", () => {
  const files = { "../docs/releases/v0.2.1-alpha.md": "two", "../docs/releases/v0.2.10.md": "ten", "../docs/releases/v10.2.1.md": "x" };
  assert.equal(notesOf("0.2.1", files), "two");
  assert.equal(notesOf("0.2.10", files), "ten");
  assert.equal(notesOf("0.2.2", files), "");
  // The released version has them.
  const at = new URL("../../../docs/releases/", import.meta.url);
  const real = Object.fromEntries(readdirSync(at).map((f) => [`docs/releases/${f}`, readFileSync(new URL(f, at), "utf8")]));
  const { version } = JSON.parse(readFileSync(new URL("../../../hosts/reader/src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  assert.ok(notesOf(version, real).length > 100, version);
});

test("every_reason_has_words", () => {
  const en = readFileSync(new URL("../../kit/src/i18n.ts", import.meta.url), "utf8");
  for (const kind of ["air_gapped", "no_answer", "refused", "not_signed", "not_installed", "failed", "missing", undefined]) {
    assert.ok(en.includes(`"updates.problem.${problemOf(kind)}"`), String(kind));
  }
});
