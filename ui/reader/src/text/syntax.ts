// One Markdown for notes and the Assistant's answers (design-language §17.18, notes-writing §6):
// CommonMark with GitHub tables, task lists and strikethrough, and formulas — `$…$` inline and
// `$$…$$` on its own lines — read as formulas, so Markdown inside them is not formatting.

import { type BlockContext, GFM, type InlineContext, type Line, type MarkdownConfig, parser } from "@lezer/markdown";

import { formulaEnd } from "./formula.ts";
import { goesOn, isRule } from "./table.ts";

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

/** A table ends where its rows end: a line without a stroke right below it is text, not a row with
 *  one cell. For any parser with GitHub tables. */
export const TableEnd: MarkdownConfig = {
  parseBlock: [
    {
      name: "TableEnd",
      endLeaf: (_, line, leaf) => !goesOn(line.text.slice(line.basePos)) && goesOn(leaf.content.split("\n", 1)[0] ?? "") && isRule(leaf.content.split("\n", 2)[1] ?? ""),
    },
  ],
};

/** Text over `===` is a heading. Over `-` it is not: a list being begun right below a line would turn
 *  that line into a heading, and `---` there is the line across that it looks like. */
export const Underlined: MarkdownConfig = {
  parseBlock: [
    {
      name: "SetextHeading",
      leaf: () => ({
        nextLine: (cx, line, leaf) => {
          // Outside the quote or list that the text is in, it is no underline of it.
          if ((line as unknown as { depth: number }).depth < cx.depth || !/^={2,}\s*$/.test(line.text.slice(line.pos))) return false;
          const mark = cx.elt("HeaderMark", cx.lineStart + line.pos, cx.lineStart + line.text.trimEnd().length);
          cx.nextLine();
          cx.addLeafElement(leaf, cx.elt("SetextHeading1", leaf.start, cx.prevLineEnd(), [...cx.parser.parseInline(leaf.content, leaf.start), mark]));
          return true;
        },
        finish: () => false,
      }),
    },
  ],
};

/** Words only, as in the cell of a table: nothing in them begins a list, a heading or a table. */
export const WordsOnly: MarkdownConfig = {
  remove: ["LinkReference", "IndentedCode", "FencedCode", "Blockquote", "HorizontalRule", "BulletList", "OrderedList", "ATXHeading", "HTMLBlock", "SetextHeading", "Table", "TaskList", "DisplayMath"],
};

/** The parser of answers and notes. */
export const markdownParser = parser.configure([GFM, MathSyntax, TableEnd, Underlined]);
/** The one of a table's cell. */
export const wordsParser = markdownParser.configure(WordsOnly);
