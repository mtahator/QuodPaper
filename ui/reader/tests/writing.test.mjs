// Pure helpers for writing notes (docs/design/notes-writing.md). Run with
// `pnpm --filter @quodpaper/reader-ui test` (Node 24 runs the TypeScript module directly).
import assert from "node:assert/strict";
import { test } from "node:test";

import { toBlocks } from "../src/text/blocks.ts";
import { formulasIn, hintsFor, insideMath, joined, nextWord, snippetOf } from "../src/notes/writing.ts";

test("formulas are found on a line, and prices are not formulas", () => {
  const line = "Energy $E = mc^2$ and $$\\int_0^1 f$$ cost $5 and $6, a \\$ sign.";
  const f = formulasIn(line);
  assert.equal(f.length, 2);
  assert.deepEqual(
    f.map((x) => [x.latex, x.display]),
    [
      ["E = mc^2", false],
      ["\\int_0^1 f", true],
    ],
  );
  assert.equal(line.slice(f[0].from, f[0].to), "$E = mc^2$");
  assert.deepEqual(formulasIn("$ x $ is not one, $x$ is"), [{ from: 18, to: 21, latex: "x", display: false }]);
  assert.deepEqual(formulasIn("no math here"), []);
});

test("the cursor is inside a formula only between its dollars", () => {
  assert.equal(insideMath("We have $\\fr"), true);
  assert.equal(insideMath("We have $x$ and "), false);
  assert.equal(insideMath("Display $$\\int"), true);
  assert.equal(insideMath("Display $$x$$ "), false);
  assert.equal(insideMath("costs \\$5 "), false);
  assert.equal(insideMath(""), false);
});

test("a hint's places become snippet fields and escaped braces stay", () => {
  assert.equal(snippetOf("\\frac{#}{#}"), "\\frac{${}}{${}}");
  assert.equal(snippetOf("\\left\\{ # \\right\\}"), "\\left\\\\{ ${} \\right\\\\}");
  assert.equal(snippetOf("\\alpha"), "\\alpha");
});

const h = (latex, about, page) => ({ latex, about, page, insert: latex, preview: "" });
const commands = [h("\\frac", "fraction"), h("\\rho", "Greek small rho"), h("\\dfrac", "fraction, full size"), h("\\partial", "partial derivative"), h("\\phi", "Greek small phi")];
const paper = [h("\\rho", "density", 3), h("T_{in}", "inlet temperature", 2)];

test("hints: the paper first, then commands that begin with what is typed, then by meaning", () => {
  assert.deepEqual(
    hintsFor("\\fr", commands, paper).map((x) => x.latex),
    ["\\frac", "\\dfrac"],
    "the command that begins with it first, then one whose meaning does",
  );
  assert.deepEqual(
    hintsFor("\\dens", commands, paper).map((x) => [x.latex, x.page]),
    [["\\rho", 3]],
    "the paper's meaning finds the symbol",
  );
  const rho = hintsFor("\\rh", commands, paper);
  assert.deepEqual(
    rho.map((x) => [x.latex, x.page]),
    [
      ["\\rho", 3],
      ["\\rho", undefined],
    ],
  );
  assert.equal(hintsFor("\\fraction", commands, paper)[0].latex, "\\frac", "by meaning");
  assert.equal(hintsFor("", commands, paper, 3).length, 3, "at most what is asked");
  assert.deepEqual(hintsFor("\\zz", commands, paper), []);
});

test("the next word of a suggestion, a formula as one word", () => {
  assert.equal(nextWord(" which grows."), 6);
  assert.equal(nextWord("grows. Then"), 6);
  assert.equal(nextWord(" $a + b$ more"), 8);
  assert.equal(nextWord(" $a + b"), 7);
  assert.equal(nextWord(""), 0);
});

test("a streamed suggestion is joined with one space when needed", () => {
  assert.equal(joined("The core", "grows."), " grows.");
  assert.equal(joined("The core ", "  grows."), "grows.");
  assert.equal(joined("The core", ", which grows."), ", which grows.");
  assert.equal(joined("", "It grows."), "It grows.");
});

/** The inline formulas an answer shows for a line. */
const inAnswer = (line) => (toBlocks(line)[0]?.children ?? []).filter((x) => x.t === "math").map((x) => x.latex);

test("the notebook and the answers read the same formulas", () => {
  const cases = [
    ["$2\\pi r$ is the length", ["2\\pi r"]],
    ["$2x$ and $10^3$", ["2x", "10^3"]],
    ["$x$2 is no formula", []],
    ["it costs $5 and $6", []],
    ["from $5-$10 a day", []],
    ["$1.2 billion (in 2015 US$) in all", []],
    ["a \\$ sign, $a \\$ b$", ["a \\$ b"]],
    ["so $$ x $$ is shown", ["x"]],
    ["$$ $$ is empty", []],
  ];
  for (const [line, latex] of cases) {
    assert.deepEqual(formulasIn(line).map((f) => f.latex), latex, `notebook: ${line}`);
    assert.deepEqual(inAnswer(line), latex, `answer: ${line}`);
  }
});
