// Writing notes without seeing Markdown (design `docs/design/notes-writing.md` §10). The notes stay
// Markdown; its marks are hidden, so every key and button that meets one has to do what is seen:
// bold is a range of words, a heading is a line. All of it is commands on the editor's state, with
// no DOM, so it is tested alone.

import { syntaxTree } from "@codemirror/language";
import { Annotation, type ChangeSpec, EditorSelection, type EditorState, Facet, StateEffect, StateField, type Transaction, type TransactionSpec, findClusterBreak } from "@codemirror/state";

type SyntaxNode = ReturnType<typeof syntaxTree>["topNode"];

/** What a command needs of the editor. */
export interface Target {
  state: EditorState;
  dispatch: (tr: Transaction) => void;
}

/** The cell of a table: words, no lines of a kind. */
export const plainWords = Facet.define<boolean, boolean>({ combine: (v) => v.some(Boolean) });
/** Already made whole (see `whole`). */
const mended = Annotation.define<boolean>();

// --- Words: bold, italic, struck out, code -----------------------------------------------------

export type Mark = "bold" | "italic" | "strike" | "code";
const MARK: Record<Mark, { node: string; text: string }> = {
  bold: { node: "StrongEmphasis", text: "**" },
  italic: { node: "Emphasis", text: "*" },
  strike: { node: "Strikethrough", text: "~~" },
  code: { node: "InlineCode", text: "`" },
};
export const MARKS = Object.keys(MARK) as Mark[];
const markOf = (node: string): Mark | undefined => MARKS.find((m) => MARK[m].node === node);

/** Words with a mark round them: all of it, and the words alone (`open` to `close`). */
interface Span {
  mark: Mark | "link";
  from: number;
  open: number;
  close: number;
  to: number;
}

function spanOf(node: SyntaxNode): Span | undefined {
  if (node.name === "Link") {
    const [open, close] = node.getChildren("LinkMark");
    return open && close ? { mark: "link", from: node.from, open: open.to, close: close.from, to: node.to } : undefined;
  }
  const mark = markOf(node.name);
  const [first, last] = [node.firstChild, node.lastChild];
  return mark && first && last && first.from !== last.from ? { mark, from: node.from, open: first.to, close: last.from, to: node.to } : undefined;
}

/** The spans that touch this range, the outer ones first. */
function spans(state: EditorState, from: number, to: number): Span[] {
  const out: Span[] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter: (n) => {
      const s = spanOf(n.node);
      if (s) out.push(s);
    },
  });
  return out;
}

const isSpace = (c: string): boolean => /^\s$/.test(c);

/** Marks for words not typed yet: bold pressed with nothing selected, or the space after a bold word
 *  (`**word **` is not bold, so the space stands outside until the next word comes). */
interface Held {
  at: number;
  marks: Mark[];
  /** The closing marks that the next word goes before. */
  joins?: { from: number; to: number };
}
const hold = StateEffect.define<Held | null>();
export const held = StateField.define<Held | null>({
  create: () => null,
  update(h, tr) {
    for (const e of tr.effects) if (e.is(hold)) return e.value;
    return h && (tr.docChanged || (tr.selection && tr.state.selection.main.head !== h.at)) ? null : h;
  },
});

/** The marks that end right here, one after the other: where they end, and which they are. */
function closing(state: EditorState, at: number): { to: number; marks: Mark[] } {
  const marks: Mark[] = [];
  let to = at;
  for (let more = true; more; ) {
    more = false;
    for (const s of spans(state, to, to)) {
      if (s.close !== to || s.open >= s.close || s.mark === "link") continue;
      marks.push(s.mark);
      to = s.to;
      more = true;
      break;
    }
  }
  return { to, marks };
}

const wrapped = (words: string, marks: Mark[]): string => {
  const open = [...marks].reverse().map((m) => MARK[m].text).join("");
  return `${open}${words}${marks.map((m) => MARK[m].text).join("")}`;
};

/** Typed text: what the marks round the cursor make of it, or nothing when it is only text. */
export function typed({ state, dispatch }: Target, from: number, to: number, text: string): boolean {
  if (from !== to || !text || text.includes("\n")) return false;
  const line = state.doc.lineAt(from);
  const start = line.from + prefixOf(state, from).to;
  const say = (spec: TransactionSpec): true => (dispatch(state.update({ userEvent: "input.type", scrollIntoView: true, ...spec })), true);
  // Before a hidden mark at the beginning of a line there is nothing to be typed.
  if (from < start) return say({ changes: { from: start, insert: text }, selection: { anchor: start + text.length } });
  const h = state.field(held, false);
  if (h?.at === from) {
    if (isSpace(text)) return say({ changes: { from, insert: text }, selection: { anchor: from + 1 }, effects: hold.of({ ...h, at: from + 1 }) });
    const { joins, marks } = h;
    if (!joins) return say({ changes: { from, insert: wrapped(text, marks) }, selection: { anchor: from + wrapped(text, marks).length - wrapped("", marks).length / 2 } });
    const run = state.sliceDoc(joins.from, joins.to);
    return say({ changes: [{ from: joins.from, to: joins.to }, { from, insert: text + run }], selection: { anchor: from - run.length + text.length } });
  }
  if (isSpace(text)) {
    const end = closing(state, from);
    if (end.to > from && !end.marks.includes("code")) return say({ changes: { from: end.to, insert: text }, selection: { anchor: end.to + 1 }, effects: hold.of({ at: end.to + 1, marks: end.marks, joins: { from, to: end.to } }) });
  }
  return false;
}

/** The parts of the selection a mark can go round: of each line its words, without what begins it
 *  and without the space at its ends. */
function parts(state: EditorState): { from: number; to: number }[] {
  const { from, to } = state.selection.main;
  const out: { from: number; to: number }[] = [];
  for (let at = from; at <= to; ) {
    const line = state.doc.lineAt(at);
    let [a, b] = [Math.max(from, line.from + prefixOf(state, line.from).to), Math.min(to, line.to)];
    for (let more = true; more && a < b; ) {
      more = false;
      if (isSpace(state.sliceDoc(a, a + 1))) (a++, (more = true));
      else if (isSpace(state.sliceDoc(b - 1, b))) (b--, (more = true));
      else
        for (const s of spans(state, a, b)) {
          if (s.from === a && s.open < b && s.to > b) (a = s.open), (more = true);
          else if (s.to === b && s.close > a && s.from < a) (b = s.close), (more = true);
        }
    }
    if (a < b) out.push({ from: a, to: b });
    at = line.to + 1;
  }
  return out;
}

const inSpan = (s: Span, from: number, to: number): boolean => (s.open <= from && s.close >= to) || (s.from === from && s.to === to);

/** Set or take away a mark: on the selection, on the word the cursor is in, else for what is typed
 *  next. */
export function toggle(mark: Mark) {
  return ({ state, dispatch }: Target): boolean => {
    const { main } = state.selection;
    if (inCode(state, main.head)) return false;
    const { node, text } = MARK[mark];
    const own = (from: number, to: number): Span[] => spans(state, from, to).filter((s) => MARK[s.mark as Mark]?.node === node);
    const say = (spec: TransactionSpec): boolean => (dispatch(state.update({ userEvent: "input.format", scrollIntoView: true, ...spec })), true);
    if (main.empty) {
      const at = main.head;
      const h = state.field(held, false);
      if (h?.at === at) {
        const marks = h.marks.includes(mark) ? h.marks.filter((m) => m !== mark) : [...h.marks, mark];
        return say({ effects: hold.of(marks.length ? { at, marks } : null) });
      }
      const inside = own(at, at).find((s) => s.open <= at && s.close >= at);
      if (inside && inside.close === at) return say({ selection: { anchor: inside.to } });
      if (inside) return say({ changes: [{ from: inside.from, to: inside.open }, { from: inside.close, to: inside.to }], selection: { anchor: at - (inside.open - inside.from) } });
      const line = state.doc.lineAt(at);
      const word = /[\p{L}\p{M}\p{N}_-]*$/u.exec(line.text.slice(0, at - line.from))?.[0] ?? "";
      const rest = /^[\p{L}\p{M}\p{N}_-]*/u.exec(line.text.slice(at - line.from))?.[0] ?? "";
      if (!word || !rest) return say({ effects: hold.of({ at, marks: [mark] }) });
      const [from, to] = [at - word.length, at + rest.length];
      return say({ changes: [{ from, insert: text }, { from: to, insert: text }], selection: { anchor: at + text.length } });
    }
    const all = parts(state);
    if (!all.length) return false;
    const off = all.every((p) => own(p.from, p.to).some((s) => inSpan(s, p.from, p.to)));
    const changes: ChangeSpec[] = [];
    for (const p of all) {
      const mine = own(p.from, p.to);
      for (const s of mine) changes.push({ from: s.from, to: s.open }, { from: s.close, to: s.to });
      if (off) {
        const s = mine.find((x) => inSpan(x, p.from, p.to));
        if (!s) continue;
        // What stands before and after the words keeps the mark.
        const before = state.sliceDoc(s.open, Math.max(s.open, p.from)).trimEnd().length;
        const after = state.sliceDoc(Math.min(s.close, p.to), s.close);
        const lead = after.length - after.trimStart().length;
        if (before) changes.push({ from: s.open, insert: text }, { from: s.open + before, insert: text });
        if (after.trim()) changes.push({ from: p.to + lead, insert: text }, { from: s.close, insert: text });
      } else {
        const from = Math.min(p.from, ...mine.map((s) => s.from));
        const to = Math.max(p.to, ...mine.map((s) => s.to));
        changes.push({ from, insert: text }, { from: to, insert: text });
      }
    }
    const set = state.changes(changes);
    const first = all[0]?.from ?? main.from;
    const last = all[all.length - 1]?.to ?? main.to;
    return say({ changes: set, selection: EditorSelection.single(set.mapPos(first, 1), set.mapPos(last, -1)) });
  };
}

// --- Lines: headings, lists, quotes ------------------------------------------------------------

export type Kind = "text" | "h1" | "h2" | "h3" | "bullet" | "number" | "task";

/** What begins a line and is not seen as text: `  > - [ ] `. Places are characters of the line. */
export interface Prefix {
  kind: Kind;
  quote: boolean;
  /** Where the sign of its kind stands (after quote marks and the space before it). */
  from: number;
  /** Where its words begin. */
  to: number;
}

const BEGINS = /^((?:\s*>(?: |$))*)(\s*)(#{1,6} +|(?:[-*+]|\d{1,9}[.)]) +(?:\[[ xX]\](?: +|$))?)?/;

const blockAt = (state: EditorState, at: number, names: RegExp): SyntaxNode | undefined => {
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(at, 1); n; n = n.parent) if (names.test(n.name)) return n;
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(at, -1); n; n = n.parent) if (names.test(n.name)) return n;
  return undefined;
};
/** Whether this place is inside a block of code. */
export const inCode = (state: EditorState, at: number): boolean => blockAt(state, at, /^(FencedCode|CodeBlock)$/) !== undefined;

export function prefixOf(state: EditorState, at: number): Prefix {
  const line = state.doc.lineAt(at);
  const none: Prefix = { kind: "text", quote: false, from: 0, to: 0 };
  if (state.facet(plainWords) || !/^\s*(>|#|[-*+] |\d+[.)] )/.test(line.text) || blockAt(state, line.from, /^(FencedCode|DisplayMath|Table|HorizontalRule)$/)) return none;
  const [, quote = "", space = "", sign = ""] = BEGINS.exec(line.text) ?? [];
  const from = quote.length + (sign ? space.length : 0);
  const kind: Kind = !sign ? "text" : sign.startsWith("#") ? (`h${Math.min(3, sign.trim().length)}` as Kind) : /\[/.test(sign) ? "task" : /^\d/.test(sign) ? "number" : "bullet";
  return { kind, quote: quote.includes(">"), from, to: from + sign.length };
}

const SIGN: Record<Exclude<Kind, "number">, string> = { text: "", h1: "# ", h2: "## ", h3: "### ", bullet: "- ", task: "- [ ] " };

function lines(state: EditorState): { from: number; to: number; text: string; number: number }[] {
  const { from, to } = state.selection.main;
  const [a, b] = [state.doc.lineAt(from).number, state.doc.lineAt(to).number];
  const all = Array.from({ length: b - a + 1 }, (_, i) => state.doc.line(a + i));
  return all.length > 1 ? all.filter((l) => l.text.trim()) : all;
}

/** Make the selected lines this kind; a second press makes them text again. */
export function setKind(kind: Kind) {
  return ({ state, dispatch }: Target): boolean => {
    const { head } = state.selection.main;
    if (state.facet(plainWords) || blockAt(state, head, /^(FencedCode|DisplayMath|Table)$/)) return false;
    const all = lines(state);
    const now = all.map((l) => prefixOf(state, l.from));
    const to = now.every((p) => p.kind === kind) ? "text" : kind;
    // Numbers go on from the line above.
    const above = all[0] && all[0].number > 1 ? /^[\s>]*(\d+)[.)] /.exec(state.doc.line(all[0].number - 1).text)?.[1] : undefined;
    const changes = all.map((l, i) => ({ from: l.from + (now[i]?.from ?? 0), to: l.from + (now[i]?.to ?? 0), insert: to === "number" ? `${Number(above ?? 0) + i + 1}. ` : SIGN[to] }));
    const set = state.changes(changes);
    dispatch(state.update({ changes: set, selection: state.selection.map(set, 1), userEvent: "input.format", scrollIntoView: true }));
    return true;
  };
}

/** Set the selected lines apart as a quote, or take that away. */
export function toggleQuote({ state, dispatch }: Target): boolean {
  if (state.facet(plainWords) || blockAt(state, state.selection.main.head, /^(FencedCode|DisplayMath|Table)$/)) return false;
  const all = lines(state);
  const off = all.every((l) => prefixOf(state, l.from).quote);
  const changes: ChangeSpec[] = all.map((l, i) => {
    if (!off) return { from: l.from, insert: "> " };
    // Text right below a quote still belongs to it: an empty line parts them.
    const parted = i === 0 && l.number > 1 && prefixOf(state, state.doc.line(l.number - 1).from).quote;
    return { from: l.from, to: l.from + (/^\s*> ?/.exec(l.text)?.[0].length ?? 0), insert: parted ? "\n" : "" };
  });
  const set = state.changes(changes);
  dispatch(state.update({ changes: set, selection: state.selection.map(set, 1), userEvent: "input.format", scrollIntoView: true }));
  return true;
}

// --- Taking away -------------------------------------------------------------------------------

/** Take away what is seen between two places, and leave no half of a pair of marks behind. */
export function removal(state: EditorState, a: number, b: number, insert = ""): TransactionSpec {
  let [from, to] = [a, b];
  if (!insert)
    for (let more = true; more; ) {
      more = false;
      for (const s of spans(state, from, to)) {
        if (s.open < s.close && from <= s.open && to >= s.close && (from > s.from || to < s.to)) {
          [from, to] = [Math.min(from, s.from), Math.max(to, s.to)];
          more = true;
        }
      }
    }
  const kept: { from: number; to: number }[] = [];
  const all = spans(state, from, to);
  for (const s of all) {
    const opens = s.from >= from && s.open <= to;
    const closes = s.close >= from && s.to <= to;
    if (opens && !closes && s.close > to) kept.push({ from: s.from, to: s.open });
    if (closes && !opens && s.open < from) kept.push({ from: s.close, to: s.to });
  }
  kept.sort((x, y) => x.from - y.from);
  const changes: { from: number; to?: number; insert?: string }[] = [];
  let at = from;
  for (const k of kept) {
    if (k.from > at) changes.push({ from: at, to: k.from });
    at = Math.max(at, k.to);
  }
  if (to > at) changes.push({ from: at, to });
  // Closing marks stay before the new text, opening ones before it too: it is what one of them held.
  const closes = kept.filter((k) => all.some((s) => s.close === k.from));
  const place = closes.length === kept.length && kept[0] ? kept[0].from : from;
  if (insert) changes.unshift({ from: place, insert });
  const spec: TransactionSpec = { changes, selection: { anchor: place + insert.length } };
  if (insert || kept.length) return spec;
  // `**word |**`: the space goes outside, else the words are no longer bold.
  const end = closing(state, to);
  const before = /\s+$/.exec(state.sliceDoc(state.doc.lineAt(from).from, from))?.[0].length ?? 0;
  if (end.to > to && before && !end.marks.includes("code") && all.concat(spans(state, to, to)).some((s) => s.close === to && s.open < from - before)) {
    const run = state.sliceDoc(to, end.to);
    const at = from - before;
    return {
      changes: { from: at, to: end.to, insert: run + state.sliceDoc(at, from) },
      selection: { anchor: at + run.length + before },
      effects: hold.of({ at: at + run.length + before, marks: end.marks, joins: { from: at, to: at + run.length } }),
    };
  }
  return spec;
}

/** Whether something hidden ends (or begins) here, and its other side. */
function over(state: EditorState, at: number, back: boolean): number {
  for (const s of spans(state, at, at)) {
    if (back && s.to === at) return s.close;
    if (back && s.open === at) return s.from;
    if (!back && s.from === at) return s.open;
    if (!back && s.close === at) return s.to;
  }
  return at;
}

/** Delete one character: the one that is seen beside the cursor. */
export function erase(back: boolean) {
  return ({ state, dispatch }: Target): boolean => {
    const { main } = state.selection;
    if (!main.empty) return false;
    const say = (spec: TransactionSpec): true => (dispatch(state.update({ userEvent: back ? "delete.backward" : "delete.forward", scrollIntoView: true, ...spec })), true);
    const line = state.doc.lineAt(main.head);
    const p = prefixOf(state, main.head);
    const begins = line.from + p.to;
    let at = main.head;
    for (let next = over(state, at, back); next !== at; next = over(state, at, back)) at = next;
    if (back && at <= begins) {
      if (p.to > p.from) return say({ changes: { from: line.from + p.from, to: begins }, selection: { anchor: line.from + p.from } });
      if (p.quote) return toggleQuote({ state, dispatch });
      return fenceBeside(state, line.number, true, say);
    }
    if (!back && at >= line.to) {
      if (line.number === state.doc.lines) return false;
      if (fenceBeside(state, line.number, false, say)) return true;
      const next = state.doc.line(line.number + 1);
      const sign = prefixOf(state, next.from).to;
      return sign > 0 && line.text.trim() ? say({ changes: { from: line.to, to: next.from + sign } }) : false;
    }
    // A formula or a place in the paper is one thing.
    const whole = blockAt(state, back ? at - 1 : at, /^(InlineMath|Link)$/);
    const place = whole && (whole.name === "InlineMath" || state.sliceDoc(whole.from, whole.to).includes("](loc:"));
    const other = place ? (back ? whole.from : whole.to) : line.from + findClusterBreak(line.text, at - line.from, !back);
    const [from, to] = back ? [other, at] : [at, other];
    const spec = removal(state, from, to);
    const simple = at === main.head && !place && Array.isArray(spec.changes) && spec.changes.length === 1 && (spec.changes[0] as { from: number; to: number }).from === from && (spec.changes[0] as { to: number }).to === to;
    return simple ? false : say(spec);
  };
}

/** A selection taken away or typed over, when that would leave half of a pair of marks. */
export function whole(tr: Transaction): Transaction | TransactionSpec {
  if (!tr.docChanged || !(tr.isUserEvent("delete") || tr.isUserEvent("input.type") || tr.isUserEvent("input.paste")) || tr.annotation(mended)) return tr;
  const { startState: state } = tr;
  const { main } = state.selection;
  if (main.empty) return tr;
  const all: { from: number; to: number; insert: string }[] = [];
  tr.changes.iterChanges((from, to, _a, _b, text) => all.push({ from, to, insert: text.toString() }));
  const [only] = all;
  if (!only || all.length > 1 || only.from !== main.from || only.to !== main.to) return tr;
  const spec = removal(state, only.from, only.to, only.insert);
  const userEvent = tr.isUserEvent("delete") ? "delete.selection" : tr.isUserEvent("input.paste") ? "input.paste" : "input.type";
  return { ...spec, userEvent, scrollIntoView: true, annotations: mended.of(true) };
}

// --- Blocks of code ----------------------------------------------------------------------------

/** A closed block of code: the numbers of its first and last line, the two with the fences. */
export function fences(state: EditorState, at: number): { first: number; last: number; node: SyntaxNode } | undefined {
  const node = blockAt(state, at, /^FencedCode$/);
  if (!node || node.getChildren("CodeMark").length < 2) return undefined;
  const [first, last] = [state.doc.lineAt(node.from).number, state.doc.lineAt(node.to).number];
  return last > first + 1 ? { first, last, node } : undefined;
}

/** Backspace at the beginning of a line below a fence, or Delete at the end of one above it: the
 *  fence is not seen, so it is not joined with. */
function fenceBeside(state: EditorState, n: number, back: boolean, say: (spec: TransactionSpec) => true): boolean {
  const beside = back ? n - 1 : n + 1;
  if (beside < 1 || beside > state.doc.lines) return false;
  const f = fences(state, state.doc.line(beside).from);
  if (!f || (beside !== f.first && beside !== f.last)) return false;
  const line = state.doc.line(n);
  if (n > f.first && n < f.last) {
    // In it: an empty block goes, words stay where they are.
    const [a, b] = [state.doc.line(f.first), state.doc.line(f.last)];
    return state.sliceDoc(a.to, b.from).trim() ? true : say({ changes: { from: a.from, to: b.to }, selection: { anchor: a.from } });
  }
  const goal = back ? state.doc.line(f.last - 1).to : state.doc.line(f.first + 1).from;
  if (line.text.trim() || state.doc.lines === f.last) return say({ selection: { anchor: goal }, userEvent: "select" });
  const cut = back ? { from: line.from - 1, to: line.to } : { from: line.from, to: Math.min(state.doc.length, line.to + 1) };
  return say({ changes: cut, selection: { anchor: back ? goal : goal - (cut.to - cut.from) } });
}

/** Where a cursor put on something hidden belongs: after what begins a line, and never on a fence.
 *  `add` is a line to be made for it at the end of the notes. */
export function settle(state: EditorState, head: number, was: number): { at: number; add?: boolean } {
  const line = state.doc.lineAt(head);
  const f = fences(state, line.from);
  if (f && (line.number === f.first || line.number === f.last)) {
    const down = was <= head;
    if (line.number === f.first) return { at: down || f.first === 1 ? state.doc.line(f.first + 1).from : state.doc.line(f.first - 1).to };
    if (!down) return { at: state.doc.line(f.last - 1).to };
    return f.last === state.doc.lines ? { at: state.doc.length + 1, add: true } : { at: state.doc.line(f.last + 1).from };
  }
  return { at: Math.max(head, line.from + prefixOf(state, line.from).to) };
}

/** The keys that go one character back: at the beginning of a line's words, to the line above. */
export function stepBack({ state, dispatch }: Target): boolean {
  const { main } = state.selection;
  const line = state.doc.lineAt(main.head);
  const p = prefixOf(state, main.head);
  if (!main.empty || !p.to || main.head !== line.from + p.to || line.number === 1) return false;
  dispatch(state.update({ selection: { anchor: line.from - 1 }, userEvent: "select", scrollIntoView: true }));
  return true;
}

/** ``` typed: a block that is closed at once, or the way out of the one it is typed in. */
export function fenceTyped({ state, dispatch }: Target, at: number, text: string): boolean {
  if (!text.endsWith("`") || !state.selection.main.empty) return false;
  const line = state.doc.lineAt(at);
  if (line.text.slice(at - line.from).trim() || line.text.slice(0, at - line.from) + text !== "```") return false;
  const f = fences(state, line.from);
  if (!f || line.number !== f.last - 1) return false;
  const end = state.doc.line(f.last);
  const last = f.last === state.doc.lines;
  dispatch(state.update({ changes: [{ from: line.from - 1, to: line.to }, ...(last ? [{ from: end.to, insert: "\n" }] : [])], selection: { anchor: end.to + 1 - (line.to - line.from + 1) }, userEvent: "input", scrollIntoView: true }));
  return true;
}

// --- Enter and Tab -----------------------------------------------------------------------------

/** Enter where a mark that is not seen would be cut or carried over. What is left, the editor's own
 *  Enter does (it goes on with a list). */
export function enter({ state, dispatch }: Target): boolean {
  const { main } = state.selection;
  if (!main.empty) return false;
  const at = main.head;
  const line = state.doc.lineAt(at);
  const say = (spec: TransactionSpec): true => (dispatch(state.update({ userEvent: "input", scrollIntoView: true, ...spec })), true);
  const fence = /^\s*(`{3,})[\w+#-]*$/.exec(line.text);
  if (fence && at === line.to && blockAt(state, line.from, /^FencedCode$/)?.getChildren("CodeMark").length === 1) return say({ changes: { from: at, insert: `\n\n${fence[1]}\n` }, selection: { anchor: at + 1 } });
  if (inCode(state, at)) return false;
  const p = prefixOf(state, at);
  const words = line.text.slice(p.to);
  if (p.to && !words.trim()) {
    // An empty point, or an empty line of a quote, ends it.
    if (p.to > p.from) return say(outdented(state, line.from) ?? { changes: { from: line.from + p.from, to: line.to }, selection: { anchor: line.from + p.from } });
    return toggleQuote({ state, dispatch });
  }
  if (p.kind.startsWith("h") && at <= line.from + p.to) return say({ changes: { from: line.from, insert: "\n" }, selection: { anchor: at + 1 } });
  // Words cut in two are bold on both lines.
  const cut = spans(state, at, at).filter((s) => s.open <= at && s.close >= at);
  if (!cut.length) return false;
  const inner = cut.filter((s) => s.open < at && s.close > at);
  if (inner.some((s) => s.mark === "link")) return false;
  const marks = inner.map((s) => s.mark as Mark).reverse();
  if (marks.length) {
    const half = wrapped("", marks);
    const n = half.length / 2;
    dispatch(state.update({ changes: { from: at, insert: half.slice(n) + half.slice(0, n) }, selection: { anchor: at + n }, userEvent: "input" }));
  } else dispatch(state.update({ selection: { anchor: cut[0]?.close === at ? Math.max(...cut.map((s) => s.to)) : Math.min(...cut.map((s) => s.from)) } }));
  return false;
}

const signAt = (state: EditorState, n: number): { indent: number; wide: number } | undefined => {
  const line = state.doc.line(n);
  const p = prefixOf(state, line.from);
  if (p.kind !== "bullet" && p.kind !== "number" && p.kind !== "task") return undefined;
  const indent = /\s*$/.exec(line.text.slice(0, p.from).replace(/^((?:\s*> ?)*)/, ""))?.[0].length ?? 0;
  return { indent, wide: /^\S+\s+/.exec(line.text.slice(p.from))?.[0].length ?? 2 };
};

function outdented(state: EditorState, from: number): TransactionSpec | undefined {
  const line = state.doc.lineAt(from);
  const own = signAt(state, line.number);
  if (!own?.indent) return undefined;
  let less = Math.min(own.indent, 2);
  for (let n = line.number - 1; n > 0; n--) {
    const up = signAt(state, n);
    if (!up) break;
    if (up.indent < own.indent) {
      less = own.indent - up.indent;
      break;
    }
  }
  const p = prefixOf(state, line.from);
  return { changes: { from: line.from + p.from - less, to: line.from + p.from } };
}

/** Tab in a list: a point goes under the one above it, or back out. In code it is four spaces. */
export function indent(more: boolean) {
  return ({ state, dispatch }: Target): boolean => {
    const { main } = state.selection;
    const line = state.doc.lineAt(main.head);
    if (inCode(state, main.head)) {
      if (!more) return false;
      dispatch(state.update(state.replaceSelection("    "), { userEvent: "input", scrollIntoView: true }));
      return true;
    }
    const own = signAt(state, line.number);
    if (!own) return false;
    if (!more) {
      const spec = outdented(state, line.from);
      if (spec) dispatch(state.update({ ...spec, userEvent: "delete.dedent" }));
      return true;
    }
    for (let n = line.number - 1; n > 0; n--) {
      const up = signAt(state, n);
      if (!up || up.indent < own.indent) break;
      if (up.indent > own.indent) continue;
      dispatch(state.update({ changes: { from: line.from + prefixOf(state, line.from).from, insert: " ".repeat(up.wide > 4 ? 2 : up.wide) }, userEvent: "input.indent" }));
      break;
    }
    return true;
  };
}

// --- What is put in ----------------------------------------------------------------------------

/** A piece on lines of its own at the cursor, with an empty line above it and a line below;
 *  `cursor` is where in it the cursor goes. */
export function ownLines(state: EditorState, piece: string, cursor = piece.length): { spec: TransactionSpec; from: number } {
  const line = state.doc.lineAt(state.selection.main.to);
  const words = line.text.slice(prefixOf(state, line.from).to).trim();
  const above = words ? line.text : line.number > 1 ? state.doc.line(line.number - 1).text : "";
  const lead = (words ? "\n" : "") + (above.trim() ? "\n" : "");
  const from = words ? line.to : line.from;
  const next = line.number < state.doc.lines ? state.doc.line(line.number + 1).text : undefined;
  const tail = next === undefined ? "\n" : next.trim() ? "\n" : "";
  return { spec: { changes: { from, to: line.to, insert: lead + piece + tail }, selection: { anchor: from + lead.length + cursor }, userEvent: "input", scrollIntoView: true }, from: from + lead.length };
}

/** A link as Markdown, or nothing when its address is none. */
export function linkText(words: string, address: string): string | undefined {
  const a = address.trim();
  const to = /^(https?:\/\/|mailto:)/i.test(a) ? a : /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(a) ? `mailto:${a}` : /^[^\s/]+\.[^\s]+$/.test(a) ? `https://${a}` : undefined;
  if (!to || /\s/.test(to)) return undefined;
  const w = words.replace(/\s+/g, " ").trim() || a;
  return `[${w.replace(/(?<!\\)([[\]])/g, "\\$1")}](${to.replace(/[()]/g, (c) => (c === "(" ? "%28" : "%29"))})`;
}

/** The link the cursor is in: its words and its address. */
export function linkAt(state: EditorState, at = state.selection.main.head): { from: number; to: number; words: string; address: string } | undefined {
  for (const s of spans(state, at, at)) {
    if (s.mark !== "link" || at < s.from || at > s.to) continue;
    const address = /^\]\(\s*<?([^\s>)]*)/.exec(state.sliceDoc(s.close, s.to))?.[1] ?? "";
    if (!address.startsWith("loc:")) return { from: s.from, to: s.to, words: state.sliceDoc(s.open, s.close).replace(/\\([[\]])/g, "$1"), address };
  }
  return undefined;
}

// --- What the buttons show ---------------------------------------------------------------------

export interface Now {
  kind: Kind;
  quote: boolean;
  marks: Mark[];
  link: boolean;
  code: boolean;
}

export function nowAt(state: EditorState): Now {
  const { main } = state.selection;
  const h = state.field(held, false);
  const p = prefixOf(state, main.head);
  const within = main.empty ? [{ from: main.head, to: main.head }] : parts(state);
  const marks =
    h?.at === main.head
      ? h.marks
      : MARKS.filter((m) => within.length > 0 && within.every((w) => spans(state, w.from, w.to).some((s) => s.mark === m && inSpan(s, w.from, w.to))));
  return { kind: p.kind, quote: p.quote, marks, link: linkAt(state) !== undefined, code: inCode(state, main.head) };
}
