// Writing notes without seeing Markdown (notes-writing §10): the commands behind the keys and the
// buttons, and the table that is edited in its cells. `|` in a state is the cursor, `[`…`]` a selection.
import assert from "node:assert/strict";
import { test } from "node:test";

import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";

import { enter, erase, fences, held, indent, linkAt, linkText, nowAt, ownLines, setKind, settle, toggle, toggleQuote, typed, whole } from "../src/notes/format.ts";
import { MathSyntax, TableEnd, Underlined } from "../src/text/syntax.ts";
import { addColumn, addRow, dropColumn, dropRow, fillFrom, moveColumn, moveRow, setSide, sheetOf, tableOf, tableText } from "../src/text/table.ts";

const extensions = [markdown({ base: markdownLanguage, extensions: [MathSyntax, TableEnd, Underlined] }), held, EditorState.transactionFilter.of(whole)];

/** An editor without a window: `‹` `›` are the ends of the selection, `¦` a cursor. */
function editor(text) {
  const a = text.search(/[‹¦]/);
  const plain = text.replace(/[‹¦]/, "");
  const b = plain.indexOf("›");
  const doc = plain.replace("›", "");
  const e = {
    state: EditorState.create({ doc, selection: { anchor: a, head: b < 0 ? a : b }, extensions }),
    dispatch(tr) {
      e.state = tr.state;
      ensureSyntaxTree(e.state, e.state.doc.length, 1000);
    },
    /** As the editor does it: ours, else the plain change. */
    type(words) {
      for (const c of words) {
        const { from, to } = e.state.selection.main;
        if (!typed(e, from, to, c)) e.dispatch(e.state.update({ ...e.state.replaceSelection(c), userEvent: "input.type" }));
      }
      return e;
    },
    back() {
      if (!erase(true)(e)) {
        const { from, to } = e.state.selection.main;
        e.dispatch(e.state.update({ changes: { from: from === to ? from - 1 : from, to }, userEvent: "delete.backward" }));
      }
      return e;
    },
    do(command) {
      command(e);
      return e;
    },
    get shown() {
      const { from, to } = e.state.selection.main;
      const t = e.state.doc.toString();
      return from === to ? `${t.slice(0, from)}¦${t.slice(from)}` : `${t.slice(0, from)}‹${t.slice(from, to)}›${t.slice(to)}`;
    },
  };
  ensureSyntaxTree(e.state, doc.length, 1000);
  return e;
}

test("bold on a selection, off again, and off for a part of it", () => {
  const e = editor("The ‹loss is ›small");
  assert.equal(e.do(toggle("bold")).shown, "The **‹loss is›** small");
  assert.deepEqual(nowAt(e.state).marks, ["bold"]);
  assert.equal(e.do(toggle("bold")).shown, "The ‹loss is› small");
  assert.equal(editor("**one ‹two› three**").do(toggle("bold")).shown, "**one** ‹two› **three**");
  assert.equal(editor("**one** ‹two›").do(toggle("italic")).shown, "**one** *‹two›*");
  assert.equal(editor("‹one **two** three›").do(toggle("bold")).shown, "**‹one two three›**");
});

test("a mark goes round the words of each line, not round what begins it", () => {
  assert.equal(editor("‹- one\n\n## two›").do(toggle("bold")).shown, "- **‹one**\n\n## **two›**");
});

test("bold pressed first is for what is typed next, also over several words", () => {
  const e = editor("A ¦").do(toggle("bold"));
  assert.deepEqual(nowAt(e.state).marks, ["bold"]);
  assert.equal(e.type("very big").shown, "A **very big¦**");
  assert.equal(e.type(" ").shown, "A **very big** ¦");
  assert.deepEqual(nowAt(e.state).marks, ["bold"], "still on after a space");
  assert.equal(e.type("x").shown, "A **very big x¦**");
  assert.equal(e.do(toggle("bold")).type(" y").shown, "A **very big x** y¦");
  assert.equal(editor("¦").do(toggle("bold")).do(toggle("italic")).type("ab c").shown.replace("¦", ""), "***ab c***");
});

test("backspace takes the letter that is seen, never half of a pair of marks", () => {
  assert.equal(editor("a **bold**¦").back().shown, "a **bol¦**");
  assert.equal(editor("a **b¦**").back().shown, "a ¦");
  assert.equal(editor("a **¦bold**").back().shown, "a¦**bold**");
  const e = editor("**bold w¦**").back();
  assert.equal(e.shown, "**bold** ¦");
  assert.equal(e.type("x").shown, "**bold x¦**");
  assert.equal(editor("see [the code](https://a.org)¦").back().shown, "see [the cod¦](https://a.org)");
  assert.equal(editor("so **$x^2$**¦ is").back().shown, "so ¦ is");
});

test("a selection that cuts a bold word leaves the rest bold", () => {
  assert.equal(editor("a **bo‹ld** and› more").back().shown.replace("¦", ""), "a **bo** more");
  assert.equal(editor("a ‹and **bo›ld**").back().shown.replace("¦", ""), "a **ld**");
  assert.equal(editor("a **‹bold›** b").back().shown, "a ¦ b");
  assert.equal(editor("a **‹bold›** b").type("x").shown, "a **x¦** b");
});

test("kinds of lines: set, changed, and taken away by a second press or by Backspace", () => {
  const e = editor("Method¦").do(setKind("h2"));
  assert.equal(e.shown, "## Method¦");
  assert.equal(e.do(setKind("bullet")).shown, "- Method¦");
  assert.equal(e.do(setKind("bullet")).shown, "Method¦");
  assert.equal(editor("‹a\nb\n\nc›").do(setKind("number")).state.doc.toString(), "1. a\n2. b\n\n3. c");
  assert.equal(editor("1. a\nb¦").do(setKind("number")).shown, "1. a\n2. b¦");
  assert.equal(editor("- [x] ¦done").back().shown, "¦done");
  assert.equal(editor("### ¦Head").back().shown, "¦Head");
  assert.equal(editor("¦").do(setKind("task")).type("read").shown, "- [ ] read¦");
});

test("quotes are set and taken away; the text after one is not in it", () => {
  assert.equal(editor("a¦").do(toggleQuote).shown, "> a¦");
  assert.equal(editor("> a\n> ¦").do(enter).shown, "> a\n\n¦");
  assert.equal(editor("> - ¦a").back().shown, "> ¦a");
});

test("Enter ends an empty point, keeps a heading whole and cuts bold words in two", () => {
  assert.equal(editor("- a\n- ¦").do(enter).shown, "- a\n¦");
  assert.equal(editor("- a\n  - ¦").do(enter).shown, "- a\n- ¦");
  assert.equal(editor("## ¦Head").do(enter).shown, "\n## ¦Head");
  assert.equal(editor("**on¦two**").do(enter).shown, "**on**¦**two**");
  assert.equal(editor("**on¦**").do(enter).shown, "**on**¦");
});

test("Tab puts a point under the one above it, Shift+Tab back", () => {
  const e = editor("1. a\n2. b¦").do(indent(true));
  assert.equal(e.shown, "1. a\n   2. b¦");
  assert.equal(e.do(indent(false)).shown, "1. a\n2. b¦");
  assert.equal(editor("- a¦").do(indent(true)).shown, "- a¦", "the first point has nothing to go under");
});

test("the fences of code are never landed on nor joined with", () => {
  const code = "a\n```python\nx = 1\n```";
  const e = editor(`${code}¦`);
  assert.deepEqual({ ...fences(e.state, 5), node: 0 }, { first: 2, last: 4, node: 0 });
  assert.equal(settle(e.state, 5, 0).at, 12, "from above: the first line of code");
  assert.equal(settle(e.state, 12 + 6, 14).add, true, "below the last fence a line is made");
  assert.equal(settle(e.state, 12 + 6, 30).at, 17, "from below: the last line of code");
  assert.equal(editor("```python\n¦x\n```").back().shown, "```python\n¦x\n```");
  assert.equal(editor("```python\n¦\n```").back().shown, "¦");
  assert.equal(editor("```python\nx\n```\n¦b").back().shown, "```python\nx¦\n```\nb");
  assert.equal(editor("```python¦").do(enter).shown, "```python\n¦\n```\n");
});

test("typing before a hidden sign goes after it", () => {
  assert.equal(editor("¦## Head").type("A ").shown, "## A ¦Head");
  assert.equal(settle(editor("¦- a").state, 0, 0).at, 2);
});

test("a piece gets lines of its own", () => {
  const e = editor("text¦\nmore");
  e.dispatch(e.state.update(ownLines(e.state, "$$x$$").spec));
  assert.equal(e.shown, "text\n\n$$x$$¦\n\nmore");
  const f = editor("¦");
  f.dispatch(f.state.update(ownLines(f.state, "---").spec));
  assert.equal(f.shown, "---¦\n");
});

test("links: an address is completed, other things are none; a link is found and read back", () => {
  assert.equal(linkText("the code", "github.com/a"), "[the code](https://github.com/a)");
  assert.equal(linkText("", "https://a.org/x(1)"), "[https://a.org/x(1)](https://a.org/x%281%29)");
  assert.equal(linkText("me", "me@a.org"), "[me](mailto:me@a.org)");
  assert.equal(linkText("x", "javascript:alert(1)"), undefined);
  assert.deepEqual(linkAt(editor("see [the c¦ode](https://a.org)").state), { from: 4, to: 29, words: "the code", address: "https://a.org" });
  assert.equal(linkAt(editor("at [p. 4](loc:4/120)¦").state), undefined);
});

test("a table is read, changed and written again", () => {
  const text = "| A | B |\n|---|---:|\n| $|x|$ | |\n| a \\| b | `c|d` | e |";
  const t = tableOf(text);
  assert.deepEqual(t, { rows: [["A", "B", ""], ["$|x|$", "", ""], ["a | b", "`c|d`", "e"]], sides: ["", "right", ""] });
  assert.deepEqual(tableOf(tableText(t)), t);
  assert.equal(tableText(t).split("\n")[1], "|---|---:|---|");
  const two = { rows: [["h", "k"], ["1", "2"]], sides: ["", "left"] };
  assert.deepEqual(addRow(two, 1).rows, [["h", "k"], ["", ""], ["1", "2"]]);
  assert.deepEqual(addColumn(two, 1), { rows: [["h", "", "k"], ["1", "", "2"]], sides: ["", "", "left"] });
  assert.deepEqual(moveColumn(two, 1, 0), { rows: [["k", "h"], ["2", "1"]], sides: ["left", ""] });
  assert.deepEqual(moveRow(two, 1, 0).rows, [["1", "2"], ["h", "k"]]);
  assert.equal(moveRow(two, 1, 2), two);
  assert.deepEqual(dropRow(dropRow(two, 0), 0).rows, [["1", "2"]]);
  assert.deepEqual(dropColumn(two, 0), { rows: [["k"], ["2"]], sides: ["left"] });
  assert.deepEqual(setSide(two, 0, "center").sides, ["center", "left"]);
});

test("cells from a spreadsheet fill a table, which grows", () => {
  assert.deepEqual(sheetOf("a\tb\r\n1\t2\r\n"), [["a", "b"], ["1", "2"]]);
  assert.equal(sheetOf("only words\nin lines"), undefined);
  assert.deepEqual(fillFrom({ rows: [["h"]], sides: [""] }, 0, 1, [["a"], ["b"]]), { rows: [["h", "a"], ["", "b"]], sides: ["", ""] });
});

test("a list begun right below a line does not make it a heading", () => {
  const names = (text) => {
    const e = editor(`${text}¦`);
    const out = [];
    ensureSyntaxTree(e.state, text.length, 1000).iterate({ enter: (n) => void out.push(n.name) });
    return out;
  };
  assert.ok(!names("Words\n-").some((n) => n.includes("Heading")));
  assert.ok(names("Words\n---").includes("HorizontalRule"));
  assert.ok(names("Words\n===").includes("SetextHeading1"));
});
