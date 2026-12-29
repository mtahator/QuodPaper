import assert from "node:assert/strict";
import { test } from "node:test";

import { latexOf, symbolRuns } from "../src/text/symbols.ts";

const symbols = [
  { symbol: "h_{i}", shown: "h_i" },
  { symbol: "\\dot{m}", shown: "m\u0307" },
  { symbol: "\\rho", shown: "ρ" },
  { symbol: "a", shown: "a" },
  { symbol: "T", shown: "T" },
  { symbol: "\\mathrm{Nu}", shown: "Nu" },
];
const drawn = (text, of = symbols) => symbolRuns(text, of).flatMap((r) => (r.latex ? [r.latex] : []));
const whole = (text) => symbolRuns(text, symbols).map((r) => r.text).join("");

test("symbols of the equation are drawn where the sentence names them", () => {
  assert.deepEqual(drawn("The flow ṁ warms by h_i, while ρ and T (and Nu) stay."), ["\\dot{m}", "h_{i}", "\\rho", "T", "\\mathrm{Nu}"]);
});

test("what is typed like a symbol is drawn too, and formulas between dollars", () => {
  assert.deepEqual(drawn("Here q_w grows with T_{in} and x^2, as $E = m c^2$ says.", []), ["q_{w}", "T_{in}", "x^{2}", "E = m c^2"]);
  assert.deepEqual(drawn("The entry a_i,j is one of many.", []), ["a_{i,j}"]);
});

test("words stay words, and nothing of the text is lost", () => {
  assert.deepEqual(drawn("This is a wall. The T-shaped one costs $5 and $6; see T's note and file_name."), []);
  for (const t of ["This is a wall, h_i.", "ṁ: ρ, T; $x_1$ (Nu)", "", "A_1,B_2, and C"]) assert.equal(whole(t), t);
});

test("characters taken from the page are no LaTeX", () => {
  assert.equal(latexOf({ symbol: "Δp0", shown: "Δp0" }), null);
  assert.equal(latexOf({ symbol: "ρ", shown: "ρ" }), "ρ");
});
