import assert from "node:assert/strict";
import { test } from "node:test";

import { bare, looksLikeSymbol, symbolFor } from "../src/intel/symbol-hover.ts";

const symbols = [
  { printed: "ρ", meaning: "the density", page: 2 },
  { printed: "Re", meaning: "the Reynolds number", page: 1 },
  { printed: "T_in", meaning: "inlet temperature", page: 3 },
  { printed: "a", meaning: "the thermal diffusivity", page: 2 },
];

test("a word of the page finds the symbol the paper defines", () => {
  assert.equal(symbolFor(symbols, "ρ,")?.meaning, "the density");
  assert.equal(symbolFor(symbols, "(Re)")?.page, 1);
  assert.equal(symbolFor(symbols, "T_in.")?.meaning, "inlet temperature");
});

test("plain words are not symbols, even when one is defined like that", () => {
  assert.equal(symbolFor(symbols, "a"), null);
  assert.equal(symbolFor(symbols, "density"), null);
  assert.equal(symbolFor(symbols, "Rex"), null);
  assert.equal(looksLikeSymbol("Nu"), true);
  assert.equal(looksLikeSymbol("ΔT"), true);
  assert.equal(looksLikeSymbol("the"), false);
  assert.equal(bare("“x2”;"), "x2");
});
