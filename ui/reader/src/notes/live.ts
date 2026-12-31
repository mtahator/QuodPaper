// The notes as they are seen (design `docs/design/notes-writing.md` §1, §6, §10): Markdown is what is
// kept, its marks are hidden, also on the line being written, and lists, tasks, formulas, code and
// places in the paper are drawn. Used by the notebook and by the cells of its tables.

import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { EditorState, type Extension, Facet, Prec, type Range } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, MatchDecorator, ViewPlugin, type ViewUpdate, WidgetType, keymap } from "@codemirror/view";
import { classHighlighter, tags } from "@lezer/highlight";
import { type MenuItem, openMenu, t } from "@quodpaper/kit";

import { goToPlace } from "../shell/frame";
import { copyText } from "../text/copy";
import { enter, erase, fences, fenceTyped, held, indent, settle, stepBack, toggle, typed, whole } from "./format";
import { MathWidget, drawingOf, redrawn } from "./math";
import { parseLoc } from "./state";
import { formulasIn } from "./writing";

/** The line being written shows its Markdown (a choice of the reader, for who writes it by hand). */
export const asWritten = Facet.define<boolean, boolean>({ combine: (v) => v.some(Boolean) });

const style = HighlightStyle.define([
  { tag: tags.heading1, fontSize: "1.35em", fontWeight: "600" },
  { tag: tags.heading2, fontSize: "1.18em", fontWeight: "600" },
  { tag: tags.heading3, fontSize: "1.05em", fontWeight: "600" },
  { tag: tags.strong, fontWeight: "600" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strikethrough, textDecoration: "line-through" },
  { tag: tags.quote, color: "var(--fg-muted)" },
  { tag: tags.link, color: "var(--accent)" },
  { tag: tags.url, color: "var(--fg-muted)" },
  { tag: tags.monospace, fontFamily: "var(--font-mono)", fontSize: "0.92em" },
  { tag: tags.processingInstruction, color: "var(--fg-muted)" },
]);

/** The button of a place in the paper. */
export function chipFor(paper: string, label: string, href: string): HTMLElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "loc-chip";
  b.textContent = label;
  b.dataset.tip = t("notes.go_to_place");
  b.setAttribute("aria-label", `${t("notes.go_to_place")}: ${label}`);
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", () => {
    const loc = parseLoc(href);
    if (loc) goToPlace(paper, loc.page, loc.y, loc.annotation);
  });
  return b;
}

class Chip extends WidgetType {
  constructor(
    readonly label: string,
    readonly href: string,
    readonly paper: string,
  ) {
    super();
  }
  override eq(o: Chip): boolean {
    return o.label === this.label && o.href === this.href;
  }
  toDOM(): HTMLElement {
    return chipFor(this.paper, this.label, this.href);
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

function chips(paper: string): Extension {
  const deco = new MatchDecorator({
    regexp: /\[(p\. \d+)\]\((loc:[^)\s]+)\)/g,
    decoration: (m) => Decoration.replace({ widget: new Chip(m[1] ?? "", m[2] ?? "", paper) }),
  });
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = deco.createDeco(view);
      }
      update(u: ViewUpdate): void {
        this.decorations = deco.updateDeco(u, this.decorations);
      }
    },
    {
      decorations: (v) => v.decorations,
      provide: (p) => EditorView.atomicRanges.of((view) => view.plugin(p)?.decorations ?? Decoration.none),
    },
  );
}

class Bullet extends WidgetType {
  override eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const s = document.createElement("span");
    s.className = "cm-bullet";
    s.textContent = "•";
    return s;
  }
}

/** A task's box (notes-writing §6): a click ticks or unticks the line, one change. */
class Check extends WidgetType {
  constructor(
    readonly done: boolean,
    readonly from: number,
    readonly to: number,
  ) {
    super();
  }
  override eq(o: Check): boolean {
    return o.done === this.done && o.from === this.from;
  }
  toDOM(view: EditorView): HTMLElement {
    const b = document.createElement("span");
    b.className = this.done ? "cm-task cm-task-done" : "cm-task";
    b.setAttribute("role", "checkbox");
    b.setAttribute("aria-checked", String(this.done));
    b.setAttribute("aria-label", this.done ? t("text.done") : t("text.to_do"));
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", () => view.dispatch({ changes: { from: this.from, to: this.to, insert: this.done ? "[ ]" : "[x]" } }));
    return b;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

/** A numbered item's number, in a small badge (priorities). */
class Badge extends WidgetType {
  constructor(readonly n: string) {
    super();
  }
  override eq(o: Badge): boolean {
    return o.n === this.n;
  }
  toDOM(): HTMLElement {
    const s = document.createElement("span");
    s.className = "cm-badge";
    s.textContent = this.n;
    return s;
  }
}

/** The languages offered for a block of code: the name a fence has, and the one people say. */
const LANGUAGES: [string, string][] = [
  ["python", "Python"],
  ["r", "R"],
  ["julia", "Julia"],
  ["javascript", "JavaScript"],
  ["typescript", "TypeScript"],
  ["java", "Java"],
  ["c", "C"],
  ["cpp", "C++"],
  ["csharp", "C#"],
  ["go", "Go"],
  ["rust", "Rust"],
  ["sql", "SQL"],
  ["bash", "Shell"],
  ["html", "HTML"],
  ["json", "JSON"],
  ["latex", "LaTeX"],
];

/** A code block's first line: its language, a press on it chooses another, and Copy. */
class CodeHead extends WidgetType {
  constructor(
    readonly lang: string,
    readonly code: string,
  ) {
    super();
  }
  override eq(o: CodeHead): boolean {
    return o.lang === this.lang && o.code === this.code;
  }
  toDOM(view: EditorView): HTMLElement {
    const head = document.createElement("span");
    head.className = "cm-code-head";
    const button = (cls: string, words: string, label: string, run: () => void): HTMLButtonElement => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = cls;
      b.textContent = words;
      b.setAttribute("aria-label", label);
      b.addEventListener("mousedown", (e) => e.preventDefault());
      b.addEventListener("click", run);
      return b;
    };
    const name = LANGUAGES.find(([l]) => l === this.lang)?.[1] ?? (this.lang || t("notes.no_language"));
    const lang = button("cm-code-lang", name, t("notes.code_language", { name }), () => {
      const set = (to: string): void => {
        const line = view.state.doc.lineAt(view.posAtDOM(head));
        const ticks = /^\s*(`{3,}|~{3,})/.exec(line.text)?.[0].length ?? line.length;
        view.dispatch({ changes: { from: line.from + ticks, to: line.to, insert: to }, userEvent: "input.format" });
        view.focus();
      };
      const items: MenuItem[] = [...LANGUAGES.map(([l, label]) => ({ label, checked: l === this.lang, run: () => set(l) })), { separator: true }, { label: t("notes.no_language"), checked: !this.lang, run: () => set("") }];
      openMenu(t("notes.languages"), items, lang.getBoundingClientRect());
    });
    head.append(lang, button("cm-code-copy", t("chat.copy"), t("text.copy_code"), () => copyText(this.code)));
    return head;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

/** A line across. */
class Across extends WidgetType {
  override eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const s = document.createElement("span");
    s.className = "cm-across";
    s.setAttribute("role", "separator");
    return s;
  }
}

const MARKS = new Set(["HeaderMark", "EmphasisMark", "CodeMark", "StrikethroughMark", "QuoteMark"]);
const CODE = new Set(["InlineCode", "FencedCode", "CodeBlock"]);

/** Markdown marks (#, **, `, >) are hidden, links show their words, list marks are bullets, and
 *  formulas are drawn. `asWritten`: not on the line being edited, which shows what was typed. */
const livePreview = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    /** What is not there as text: the cursor goes over it, not into it. */
    hidden: DecorationSet = Decoration.none;
    constructor(view: EditorView) {
      this.decorations = this.build(view);
    }
    update(u: ViewUpdate): void {
      const arrived = u.transactions.some((tr) => tr.effects.some((e) => e.is(redrawn)));
      if (arrived || u.docChanged || u.selectionSet || u.viewportChanged || u.focusChanged || syntaxTree(u.state) !== syntaxTree(u.startState)) this.decorations = this.build(u.view);
    }
    build(view: EditorView): DecorationSet {
      const out: Range<Decoration>[] = [];
      const doc = view.state.doc;
      const { main } = view.state.selection;
      const written = view.state.facet(asWritten);
      const active = new Set<number>();
      if (view.hasFocus && written) for (const r of view.state.selection.ranges) for (let l = doc.lineAt(r.from).number; l <= doc.lineAt(r.to).number; l++) active.add(l);
      const tree = syntaxTree(view.state);
      // Formulas first: Markdown inside them (a `*` in `$a*b$`) is not formatting.
      const formulas: { from: number; to: number }[] = [];
      for (const { from, to } of view.visibleRanges) {
        for (let n = doc.lineAt(from).number; n <= doc.lineAt(to).number; n++) {
          const line = doc.line(n);
          for (const f of formulasIn(line.text)) {
            const a = line.from + f.from;
            const b = line.from + f.to;
            const inside = tree.resolveInner(a, 1);
            let code = false;
            for (let c: typeof inside | null = inside; c; c = c.parent) if (CODE.has(c.name)) code = true;
            if (code) continue;
            formulas.push({ from: a, to: b });
            // One being typed, with the cursor between its signs, is text.
            const typing = view.hasFocus && main.empty && main.head > a && main.head < b;
            const d = active.has(n) || typing ? undefined : drawingOf(view, f.latex, f.display);
            out.push(d ? Decoration.replace({ widget: new MathWidget(f.latex, d, f.display) }).range(a, b) : Decoration.mark({ class: "cm-math" }).range(a, b));
          }
        }
      }
      const inMath = (pos: number): boolean => formulas.some((f) => pos >= f.from && pos < f.to);
      for (const { from, to } of view.visibleRanges) {
        tree.iterate({
          from,
          to,
          enter: (node) => {
            const line = doc.lineAt(node.from);
            if (node.name === "Blockquote") {
              for (let l = line.number; l <= doc.lineAt(node.to).number; l++) out.push(Decoration.line({ class: "cm-quote-line" }).range(doc.line(l).from));
            }
            if (node.name === "Table") {
              for (let l = line.number; l <= doc.lineAt(node.to).number; l++) out.push(Decoration.line({ class: "cm-table-line" }).range(doc.line(l).from));
              return false;
            }
            if (node.name === "FencedCode") {
              // A tinted block coloured by its language; the fences give way to a header with Copy.
              const last = doc.lineAt(node.to).number;
              const editing = [...active].some((n) => n >= line.number && n <= last);
              for (let l = line.number; l <= last; l++) {
                const cls = `cm-code-line${l === line.number ? " cm-code-first" : ""}${l === last ? " cm-code-last" : ""}`;
                out.push(Decoration.line({ class: cls }).range(doc.line(l).from));
              }
              if (!editing && last > line.number && (written || fences(view.state, node.from))) {
                const info = node.node.getChild("CodeInfo");
                const text = node.node.getChild("CodeText");
                const lang = info ? doc.sliceString(info.from, info.to).trim() : "";
                out.push(Decoration.replace({ widget: new CodeHead(lang, text ? doc.sliceString(text.from, text.to) : "") }).range(line.from, line.to));
                const close = doc.line(last);
                if (/^\s*(`{3,}|~{3,})\s*$/.test(close.text)) out.push(Decoration.replace({}).range(close.from, close.to));
              }
              return false;
            }
            if (node.name === "InlineCode") out.push(Decoration.mark({ class: "cm-inline-code" }).range(node.from, node.to));
            if (active.has(line.number) || inMath(node.from)) return;
            // A sign without the space after it is still being typed.
            const alone = view.hasFocus && main.head === node.to && line.to === node.to;
            if (node.name === "HorizontalRule") {
              if (!alone) out.push(Decoration.replace({ widget: new Across() }).range(node.from, node.to));
              return false;
            }
            if (node.name === "TaskMarker") {
              const done = /x/i.test(doc.sliceString(node.from, node.to));
              out.push(Decoration.replace({ widget: new Check(done, node.from, node.to) }).range(node.from, node.to));
              return;
            }
            if (node.name === "ListMark" && node.node.parent?.getChild("Task")) {
              // A task's box stands for its bullet.
              const end = doc.sliceString(node.to, node.to + 1) === " " ? node.to + 1 : node.to;
              out.push(Decoration.replace({}).range(node.from, end));
              return;
            }
            if ((node.name === "ListMark" || node.name === "HeaderMark" || node.name === "QuoteMark") && alone) return;
            if (node.name === "ListMark" && /^\d+[.)]$/.test(doc.sliceString(node.from, node.to))) {
              out.push(Decoration.replace({ widget: new Badge(doc.sliceString(node.from, node.to - 1)) }).range(node.from, node.to));
              return;
            }
            if (node.name === "Link") {
              // `[words](address)` shows its words; location chips have their own button.
              const marks = node.node.getChildren("LinkMark");
              const url = node.node.getChild("URL");
              const open = marks[0];
              const close = marks[1];
              if (!open || !close || (url && doc.sliceString(url.from, url.to).startsWith("loc:"))) return false;
              out.push(Decoration.replace({}).range(open.from, open.to));
              out.push(Decoration.mark({ class: "cm-link-words" }).range(open.to, close.from));
              out.push(Decoration.replace({}).range(close.from, node.to));
              return false;
            }
            if (node.name === "ListMark" && /^[-*+]$/.test(doc.sliceString(node.from, node.to))) {
              out.push(Decoration.replace({ widget: new Bullet() }).range(node.from, node.to));
              return;
            }
            if (!MARKS.has(node.name)) return;
            // A heading or quote mark takes the space after it too.
            const end = (node.name === "HeaderMark" || node.name === "QuoteMark") && doc.sliceString(node.to, node.to + 1) === " " ? node.to + 1 : node.to;
            if (end > node.from) out.push(Decoration.replace({}).range(node.from, end));
          },
        });
      }
      const all = Decoration.set(out, true);
      this.hidden = written ? Decoration.none : all.update({ filter: (from, to, d) => to > from && d.spec.class === undefined });
      return all;
    }
  },
  {
    decorations: (v) => v.decorations,
    provide: (p) => EditorView.atomicRanges.of((view) => view.plugin(p)?.hidden ?? Decoration.none),
  },
);

/** The keys and the cursor where marks are hidden: they meet what is seen. */
const unseen: Extension = [
  held,
  EditorState.transactionFilter.of(whole),
  EditorState.transactionFilter.of((tr) => {
    const { main } = tr.newSelection;
    if (tr.docChanged || !tr.selection || !main.empty || !tr.isUserEvent("select")) return tr;
    const to = settle(tr.startState, main.head, tr.startState.selection.main.head);
    if (to.add) return [tr, { changes: { from: tr.startState.doc.length, insert: "\n" }, selection: { anchor: to.at }, sequential: true }];
    return to.at === main.head ? tr : [tr, { selection: { anchor: to.at }, sequential: true }];
  }),
  EditorView.inputHandler.of((view, from, to, text) => !view.composing && (fenceTyped(view, from, text) || typed(view, from, to, text))),
  // Before the keys of the Markdown language, which know only its text.
  Prec.high(
    keymap.of([
      { key: "Backspace", run: erase(true) },
      { key: "Delete", run: erase(false) },
      { key: "Enter", run: enter },
      { key: "Tab", run: indent(true), shift: indent(false) },
      { key: "ArrowLeft", run: (v) => v.textDirectionAt(v.state.selection.main.head) === 0 && stepBack(v) },
      { key: "ArrowRight", run: (v) => v.textDirectionAt(v.state.selection.main.head) === 1 && stepBack(v) },
      { key: "Mod-ArrowLeft", run: (v) => v.textDirectionAt(v.state.selection.main.head) === 0 && stepBack(v) },
    ]),
  ),
];

/** Words as they are seen, for the notebook and for a cell of a table. */
export function seen(paper: string, written: boolean): Extension {
  return [
    syntaxHighlighting(style),
    syntaxHighlighting(classHighlighter),
    livePreview,
    chips(paper),
    keymap.of([
      { key: "Mod-b", run: toggle("bold") },
      { key: "Mod-i", run: toggle("italic") },
    ]),
    asWritten.of(written),
    written ? held : unseen,
  ];
}

