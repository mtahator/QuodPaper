import assert from "node:assert/strict";
import { test } from "node:test";

import { caretAt, inWord } from "../src/viewer/caret.ts";

/** A page of lines `[x, y, text]`, letters 10 wide and 10 high; one is a line of its own, as the engine tells it. */
function page(lines, rtl = false) {
  const pt = { text: "", boxes: [], lines: [], words: [] };
  for (const [x, y, text] of lines) {
    const start = pt.boxes.length;
    const chars = Array.from(text);
    const box = (i) => (rtl ? [x + (chars.length - 1 - i) * 10, y, x + (chars.length - i) * 10, y + 10] : [x + i * 10, y, x + (i + 1) * 10, y + 10]);
    chars.forEach((c, i) => pt.boxes.push(c === " " ? null : box(i)));
    for (const m of text.matchAll(/\S+/g)) pt.words.push({ start: start + m.index, end: start + m.index + m[0].length });
    pt.lines.push({ start, end: start + chars.length, rect: { x0: x, y0: y, x1: x + chars.length * 10, y1: y + 10 } });
    pt.boxes.push(null);
    pt.text += `${text}\n`;
  }
  return pt;
}

// A heading, a line of text, a fraction with its number, and the text after it.
const p = page([
  [0, 0, "HEADING"],
  [0, 100, "the flow is then given by"],
  [100, 125, "a+b"],
  [110, 140, "c"],
  [230, 132, "(3)"],
  [0, 165, "where a is short."],
]);
const at = (word) => p.text.indexOf(word);

test("over a letter it is before or after it", () => {
  assert.equal(caretAt(p, 42, 105), at("flow"));
  assert.equal(caretAt(p, 48, 105), at("flow") + 1);
});

test("empty places in an equation stay in the equation", () => {
  const first = at("a+b");
  const last = at("(3)") + 3;
  for (let x = 90; x <= 260; x += 5)
    for (let y = 124; y <= 151; y += 3) {
      const c = caretAt(p, x, y);
      assert.ok(c >= first && c <= last, `${x},${y}: ${c}`);
    }
  // Left of the fraction: where it begins.
  assert.equal(caretAt(p, 60, 130), first);
});

test("beside a short line it is the end of that line", () => {
  assert.equal(caretAt(p, 240, 170), at("short.") + 6);
  assert.equal(caretAt(p, -30, 105), at("the flow"));
  assert.equal(caretAt(p, 5, 400), at("where"));
});

test("of two columns it is the nearer one", () => {
  const two = page([
    [0, 0, "left one"],
    [0, 12, "left two"],
    [200, 0, "right one"],
    [200, 12, "right two"],
  ]);
  assert.equal(caretAt(two, 95, 17), two.text.indexOf("left two") + 8);
  assert.equal(caretAt(two, 190, 17), two.text.indexOf("right two"));
});

test("a word written from right to left begins at its right edge", () => {
  const fa = page([[0, 0, "سلام"]], true);
  assert.equal(caretAt(fa, 39, 5), 0);
  assert.equal(caretAt(fa, 1, 5), 4);
});

test("a place is told in the shown word, without its soft hyphen", () => {
  const h = page([[0, 0, "a co\u00adop 𝑥y"]]);
  assert.deepEqual(inWord(h, 6), { start: 2, offset: 3 });
  assert.deepEqual(inWord(h, 9), { start: 8, offset: 2 });
  assert.deepEqual(inWord(h, 1), { start: 0, offset: 1 });
  assert.equal(inWord(page([]), 0), null);
  assert.equal(caretAt(page([]), 1, 1), null);
});
