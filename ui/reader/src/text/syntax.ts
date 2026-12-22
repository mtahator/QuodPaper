// One Markdown for notes and the Assistant's answers (design-language §17.18, notes-writing §6):
// CommonMark with GitHub tables, task lists and strikethrough, and formulas — `$…$` inline and
// `$$…$$` on its own lines — read as formulas, so Markdown inside them is not formatting.

import { type BlockContext, GFM, type InlineContext, type Line, type MarkdownConfig, parser } from "@lezer/markdown";

import { formulaEnd } from "./formula.ts";

const DOLLAR = 36;

/** `$…$` and `$$…$$` within a line (the grammar is `formula.ts`). */
function inlineMath(cx: InlineContext, next: number, pos: number): number {
  if (next !== DOLLAR) return -1;
  const from = Math.max(cx.offset, pos - 1);
  const end = formulaEnd(cx.slice(from, cx.end), pos - from);
  if (end < 0) return -1;
  const to = from + end;
  const mark = cx.char(pos + 1) === DOLLAR ? 2 : 1;
  return cx.addElement(cx.elt("InlineMath", pos, to, [cx.elt("MathMark", pos, pos + mark), cx.elt("MathMark", to - mark, to)]));
}

/** `$$` opening a line, closed by a line holding `$$`: one formula over several lines. */
function displayMath(cx: BlockContext, line: Line): boolean {
  const text = line.text.slice(line.pos);
  if (!text.startsWith("$$") || text.slice(2).includes("$$")) return false;
  const from = cx.lineStart + line.pos;
  while (cx.nextLine()) {
    const at = line.text.indexOf("$$");
    if (at >= 0) {
      const to = cx.lineStart + at + 2;
      cx.nextLine();
      cx.addElement(cx.elt("DisplayMath", from, to));
      return true;
    }
  }
  cx.addElement(cx.elt("DisplayMath", from, cx.prevLineEnd()));
  return true;
}

/** The formula syntax, for any Markdown parser (also the notes editor's). */
export const MathSyntax: MarkdownConfig = {
  defineNodes: [{ name: "InlineMath" }, { name: "DisplayMath", block: true }, { name: "MathMark" }],
  parseInline: [{ name: "InlineMath", parse: inlineMath, before: "Emphasis" }],
  parseBlock: [{ name: "DisplayMath", parse: displayMath, before: "FencedCode" }],
};

/** The parser of answers and notes. */
export const markdownParser = parser.configure([GFM, MathSyntax]);
