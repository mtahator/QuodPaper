// A table in the notes, written in its own cells (design `docs/design/notes-writing.md` §10). What is
// kept stays Markdown: every change in a cell is a change of its row in the text, so undo, saving and
// earlier versions know nothing of tables. A cell being written is a small editor of its own that
// shows words as the notebook does; the others are drawn by the engine that draws answers.

import { completionStatus } from "@codemirror/autocomplete";
import { defaultKeymap, redo, undo } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { syntaxTree } from "@codemirror/language";
import { type ChangeSpec, EditorState, type Extension, Prec, StateField, Transaction } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, WidgetType, keymap, placeholder } from "@codemirror/view";
import type { BlobRef } from "@quodpaper/bindings";
import { Icon, IconButton, type IconName, type MenuItem, openMenu, t } from "@quodpaper/kit";
import { type Accessor, For, Index, type JSX, Show, batch, createEffect, createMemo, createSignal, on, onCleanup, onMount } from "solid-js";
import { render } from "solid-js/web";

import { RichText } from "../text/RichText";
import { MathSyntax, WordsOnly } from "../text/syntax";
import { type Side, type TableText, addColumn, addRow, cellIn, cellOut, cellsOf, dropColumn, dropRow, fillFrom, moveColumn, moveRow, setSide, sheetOf, tableOf, tableText } from "../text/table";
import { ownLines, plainWords, settle } from "./format";
import { seen } from "./live";
import { mathHints } from "./math";
import { showsSigns, target, unwatch, watched } from "./target";

/** What the cells need of the notebook they are in. */
export interface Around {
  paper: string;
  file?: BlobRef;
  /** Draws a place in the paper. */
  chip: (label: string, href: string) => HTMLElement;
}

/** What stands before a table that is inside a quote. */
const BEFORE = /^[\s>]*/;

interface Place {
  r: number;
  c: number;
  /** Where in the window it was pressed, and the formula of the cell that was. */
  x?: number;
  y?: number;
  formula?: number;
}
interface Grid {
  text: (t: string) => void;
  go: (p: Place) => void;
  end: () => void;
}
const grids = new WeakMap<HTMLElement, Grid>();

class Drawn extends WidgetType {
  constructor(
    readonly text: string,
    readonly quoted: boolean,
    readonly around: Around,
  ) {
    super();
  }
  override eq(o: Drawn): boolean {
    return o.text === this.text && o.quoted === this.quoted;
  }
  override get estimatedHeight(): number {
    return (this.text.split("\n").length - 1) * 31 + 14;
  }
  override toDOM(view: EditorView): HTMLElement {
    const box = document.createElement("div");
    box.className = this.quoted ? "cm-table-drawn cm-quote-line" : "cm-table-drawn";
    const [text, setText] = createSignal(this.text);
    const grid: Grid = { text: setText, go: () => {}, end: () => {} };
    const end = render(() => <Table view={view} box={box} text={text()} around={this.around} give={(go) => (grid.go = go)} />, box);
    // Formulas are drawn a moment later, and the panel can change its width: the editor measures again.
    const watch = new ResizeObserver(() => view.requestMeasure());
    watch.observe(box);
    grid.end = () => {
      watch.disconnect();
      end();
    };
    grids.set(box, grid);
    return box;
  }
  /** The same table with other words: the cell being written stays as it is. */
  override updateDOM(box: HTMLElement): boolean {
    const grid = grids.get(box);
    if (!grid) return false;
    box.classList.toggle("cm-quote-line", this.quoted);
    grid.text(this.text);
    return true;
  }
  override destroy(box: HTMLElement): void {
    grids.get(box)?.end();
    grids.delete(box);
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

function draw(state: EditorState, around: Around): DecorationSet {
  const { doc } = state;
  const out: ReturnType<Decoration["range"]>[] = [];
  syntaxTree(state).iterate({
    enter: (node) => {
      if (node.name !== "Table") return;
      const first = doc.lineAt(node.from);
      const { to } = doc.lineAt(node.to);
      const before = doc.sliceString(first.from, node.from);
      // The first line also holds a list's mark: it stays as it is written.
      if (/[^\s>]/.test(before)) return false;
      const text = doc
        .sliceString(first.from, to)
        .split("\n")
        .map((l) => l.replace(BEFORE, ""))
        .join("\n");
      out.push(Decoration.replace({ widget: new Drawn(text, before.includes(">"), around), block: true }).range(first.from, to));
      return false;
    },
  });
  return Decoration.set(out);
}

const field = StateField.define<{ around: Around | null; drawn: DecorationSet }>({
  create: () => ({ around: null, drawn: Decoration.none }),
  // A long text is parsed in parts: a table can be found later than it was written.
  update: (was, tr) => (was.around && (tr.docChanged || syntaxTree(tr.state) !== syntaxTree(tr.startState)) ? { around: was.around, drawn: draw(tr.state, was.around) } : was),
  provide: (f) => EditorView.decorations.from(f, (s) => s.drawn),
});

/** The table that touches this range, if one is there. */
function tableAt(state: EditorState, a: number, b = a): { from: number; to: number } | undefined {
  let found: { from: number; to: number } | undefined;
  state.field(field, false)?.drawn.between(a, b, (from, to) => {
    found ??= { from, to };
  });
  return found;
}

/** Go into the table that begins at `from`: to a cell, or to the last one. */
export function enterTable(view: EditorView, from: number, place: Place | "last"): void {
  const find = (): boolean => {
    const box = [...view.contentDOM.querySelectorAll<HTMLElement>(":scope .cm-table-drawn")].find((b) => view.posAtDOM(b) === from);
    const grid = box && grids.get(box);
    if (!grid) return false;
    grid.go(place === "last" ? { r: Infinity, c: Infinity } : place);
    return true;
  };
  if (find()) return;
  // Not drawn yet, or out of sight.
  view.dispatch({ effects: EditorView.scrollIntoView(from, { y: "center" }) });
  requestAnimationFrame(() => requestAnimationFrame(find));
}

/** Put a table at the cursor and go into its first cell. */
export function insertTable(view: EditorView, table: TableText): void {
  const { spec, from } = ownLines(view.state, tableText(table));
  view.dispatch(spec);
  enterTable(view, from, { r: 0, c: 0 });
}

// --- The table itself --------------------------------------------------------------------------

const SIDES: { side: Side; icon: IconName; label: "notes.table_left" | "notes.table_center" | "notes.table_right" }[] = [
  { side: "left", icon: "align-start", label: "notes.table_left" },
  { side: "center", icon: "align-center", label: "notes.table_center" },
  { side: "right", icon: "align-end", label: "notes.table_right" },
];
/** Where a press does not leave the cell: the table, the buttons, the cards and the menus. */
const STAYS = ".notes-bar, .notes-card, .ep-menu, .cm-tooltip";

function Table(props: { view: EditorView; box: HTMLElement; text: string; around: Around; give: (go: (p: Place) => void) => void }): JSX.Element {
  const table = createMemo(() => tableOf(props.text));
  const [at, setAt] = createSignal<Place | null>(null, { equals: false });
  const main = props.view;
  const wide = (): number => table().sides.length;
  const high = (): number => table().rows.length;

  const range = (): { from: number; to: number } => {
    const from = main.posAtDOM(props.box);
    return tableAt(main.state, from) ?? { from, to: from };
  };
  const go = (p: Place): void => {
    const to = { ...p, r: Math.max(0, Math.min(high() - 1, p.r)), c: Math.max(0, Math.min(wide() - 1, p.c)) };
    // The notebook's own cursor waits at the table, so that undo and Continue begin from here.
    const { from } = range();
    if (main.state.selection.main.head !== from) main.dispatch({ selection: { anchor: from } });
    setAt(to);
  };
  props.give(go);

  /** Write the whole table anew, and go to a cell of it. */
  const change = (to: TableText, next?: Place): void => {
    const { from, to: end } = range();
    const before = BEFORE.exec(main.state.doc.lineAt(from).text)?.[0] ?? "";
    const insert = tableText(to)
      .split("\n")
      .map((l) => before + l)
      .join("\n");
    if (insert !== main.state.sliceDoc(from, end)) main.dispatch({ changes: { from, to: end, insert }, selection: { anchor: from }, userEvent: "input.table" });
    if (next) go(next);
  };
  /** Write one cell: a change of its words in its row. */
  const write = (r: number, c: number, words: string, event: string | undefined): void => {
    const { doc } = main.state;
    const line = doc.line(doc.lineAt(range().from).number + r + (r > 0 ? 1 : 0));
    const skip = BEFORE.exec(line.text)?.[0].length ?? 0;
    const cell = cellsOf(line.text.slice(skip))[c];
    const insert = cellOut(words);
    if (!cell) return change({ ...table(), rows: table().rows.map((row, y) => row.map((w, x) => (y === r && x === c ? words : w))) });
    const [from, to] = [line.from + skip + cell.from, line.from + skip + cell.to];
    if (main.state.sliceDoc(from, to) === insert) return;
    main.dispatch({ changes: { from, to, insert }, userEvent: event ?? "input" });
  };

  /** Out of the table, to the line above it or below; one is made where there is none. */
  const leave = (down: boolean): void => {
    const { from, to } = range();
    const { doc } = main.state;
    setAt(null);
    let changes: ChangeSpec | undefined;
    let anchor = down ? to + 1 : from - 1;
    if (down && to === doc.length) changes = { from: to, insert: "\n" };
    else if (!down && from === 0) [changes, anchor] = [{ from: 0, insert: "\n" }, 0];
    else anchor = Math.min(doc.length, settle(main.state, anchor, from).at);
    main.dispatch({ changes, selection: { anchor }, scrollIntoView: true });
    main.focus();
  };
  const drop = (): void => {
    const { from, to } = range();
    setAt(null);
    main.dispatch({ changes: { from, to: Math.min(main.state.doc.length, to + 1) }, selection: { anchor: from }, userEvent: "delete.table" });
    main.focus();
  };

  const next = (r: number, c: number, by: 1 | -1): void => {
    const n = r * wide() + c + by;
    if (n < 0) return leave(false);
    if (n >= high() * wide()) return change(addRow(table(), high()), { r: high(), c: 0 });
    go({ r: Math.floor(n / wide()), c: n % wide() });
  };
  const items = ({ r, c }: Place): MenuItem[] => {
    const now = table();
    return [
      { label: t("notes.table_row_above"), icon: "plus", run: () => change(addRow(now, r), { r, c }) },
      { label: t("notes.table_add_row"), icon: "plus", run: () => change(addRow(now, r + 1), { r: r + 1, c }) },
      { label: t("notes.table_column_before"), icon: "plus", run: () => change(addColumn(now, c), { r, c }) },
      { label: t("notes.table_add_column"), icon: "plus", run: () => change(addColumn(now, c + 1), { r, c: c + 1 }) },
      { separator: true },
      { label: t("notes.table_row_up"), icon: "arrow-up", disabled: r === 0, run: () => change(moveRow(now, r, r - 1), { r: r - 1, c }) },
      { label: t("notes.table_row_down"), icon: "arrow-down", disabled: r === high() - 1, run: () => change(moveRow(now, r, r + 1), { r: r + 1, c }) },
      { label: t("notes.table_column_left"), icon: "arrow-left", disabled: c === 0, run: () => change(moveColumn(now, c, c - 1), { r, c: c - 1 }) },
      { label: t("notes.table_column_right"), icon: "arrow-right", disabled: c === wide() - 1, run: () => change(moveColumn(now, c, c + 1), { r, c: c + 1 }) },
      { separator: true },
      { label: t("notes.table_drop_row"), icon: "minus", disabled: high() === 1, run: () => change(dropRow(now, r), { r, c }) },
      { label: t("notes.table_drop_column"), icon: "minus", disabled: wide() === 1, run: () => change(dropColumn(now, c), { r, c }) },
      { label: t("notes.table_drop"), icon: "trash", danger: true, run: drop },
    ];
  };

  // Undo can take away the row being written: the nearest cell goes on.
  createEffect(
    on(table, () => {
      const p = at();
      if (p && (p.r >= high() || p.c >= wide())) setAt({ r: Math.min(p.r, high() - 1), c: Math.min(p.c, wide() - 1) });
    }),
  );
  // Or the whole table: the notebook takes the keys back.
  onCleanup(() => {
    if (at()) requestAnimationFrame(() => main.dom.isConnected && document.activeElement === document.body && main.focus());
  });
  // The tools below the table are in sight with the cell; in a table taller than the notes, the cell is.
  createEffect(() => {
    if (!at()) return;
    const frame = requestAnimationFrame(() => {
      for (const part of [".note-table-tools", ".note-cell"]) props.box.querySelector(part)?.scrollIntoView({ block: "nearest", inline: "nearest" });
    });
    onCleanup(() => cancelAnimationFrame(frame));
  });
  // A press anywhere else ends the writing in the cell.
  createEffect(() => {
    if (!at()) return;
    const away = (e: PointerEvent): void => {
      if (e.target instanceof Element && !props.box.contains(e.target) && !e.target.closest(STAYS)) setAt(null);
    };
    window.addEventListener("pointerdown", away, true);
    onCleanup(() => window.removeEventListener("pointerdown", away, true));
  });

  const press = (e: MouseEvent, r: number, c: number): void => {
    const el = e.target as Element;
    if (el.closest("button, a, .note-cell")) return;
    const cell = e.currentTarget as HTMLElement;
    const formula = el.closest(".rt-math");
    go({ r, c, x: e.clientX, y: e.clientY, formula: formula ? [...cell.querySelectorAll(".rt-math")].indexOf(formula) : undefined });
  };
  const isAt = (r: number, c: number): boolean => at()?.r === r && at()?.c === c;

  return (
    <div class="note-table" classList={{ writing: at() !== null }}>
      <div class="rt-table-wrap">
        <table class="rt-table">
          <tbody>
            <Index each={table().rows}>
              {(row, r) => (
                <tr>
                  <Index each={row()}>
                    {(words, c) => {
                      const cell = (): JSX.Element => (
                        <Show when={isAt(r, c)} fallback={<Show when={words()} fallback={<span class="note-cell-empty">{r === 0 && at() ? t("notes.table_heading") : "\u200b"}</span>}>{(w) => <RichText text={w()} words still cite={(_, written) => written} place={props.around.chip} />}</Show>}>
                          <Cell main={main} words={words} head={r === 0} place={at as Accessor<Place>} around={props.around} label={t("notes.table_cell", { row: r + 1, column: c + 1 })} write={(w, event) => write(r, c, w, event)} next={(by) => next(r, c, by)} down={(by) => (r + by < 0 ? leave(false) : r + by >= high() ? leave(true) : go({ r: r + by, c }))} enter={() => (r + 1 < high() ? go({ r: r + 1, c }) : change(addRow(table(), high()), { r: r + 1, c }))} leave={() => leave(true)} fill={(cells) => change(fillFrom(table(), r, c, cells), { r, c })} />
                        </Show>
                      );
                      const all = {
                        get "data-tip"() {
                          return at() ? undefined : t("notes.edit_table");
                        },
                        get "data-on"() {
                          return isAt(r, c) ? "" : undefined;
                        },
                        get style(): JSX.CSSProperties {
                          return { "text-align": table().sides[c] || undefined };
                        },
                        onMouseDown: (e: MouseEvent) => void ((e.target as Element).closest(".note-cell") || e.preventDefault()),
                        onClick: (e: MouseEvent) => press(e, r, c),
                        onContextMenu: (e: MouseEvent) => {
                          e.preventDefault();
                          if (!isAt(r, c)) go({ r, c });
                          openMenu(t("notes.table_more"), items({ r, c }), { x: e.clientX, y: e.clientY });
                        },
                      };
                      return r === 0 ? <th {...all}>{cell()}</th> : <td {...all}>{cell()}</td>;
                    }}
                  </Index>
                </tr>
              )}
            </Index>
          </tbody>
        </table>
      </div>
      <Show when={at()}>
        {(p) => (
          <div class="note-table-tools" role="toolbar" aria-label={t("notes.table_tools")} onMouseDown={(e) => e.preventDefault()}>
            <button type="button" class="note-table-add" data-tip={t("notes.table_add_row")} aria-label={t("notes.table_add_row")} onClick={() => change(addRow(table(), p().r + 1), { r: p().r + 1, c: p().c })}>
              <Icon name="plus" size={16} /> {t("notes.table_row")}
            </button>
            <button type="button" class="note-table-add" data-tip={t("notes.table_add_column")} aria-label={t("notes.table_add_column")} onClick={() => change(addColumn(table(), p().c + 1), { r: p().r, c: p().c + 1 })}>
              <Icon name="plus" size={16} /> {t("notes.table_column")}
            </button>
            <span class="notes-bar-gap" />
            <For each={SIDES}>
              {(s) => (
                <IconButton icon={s.icon} size="sm" label={t(s.label)} pressed={(table().sides[p().c] || "left") === s.side} onClick={() => change(setSide(table(), p().c, table().sides[p().c] === s.side ? "" : s.side), { r: p().r, c: p().c })} />
              )}
            </For>
            <span class="ep-spacer" />
            <IconButton icon="ellipsis" size="sm" label={t("notes.table_more")} aria-haspopup="menu" onClick={(e) => openMenu(t("notes.table_more"), items(p()), e.currentTarget.getBoundingClientRect())} />
          </div>
        )}
      </Show>
    </div>
  );
}

/** The cell being written. */
function Cell(props: {
  main: EditorView;
  words: Accessor<string>;
  head: boolean;
  place: Accessor<Place>;
  around: Around;
  label: string;
  write: (words: string, event: string | undefined) => void;
  next: (by: 1 | -1) => void;
  down: (by: 1 | -1) => void;
  enter: () => void;
  leave: () => void;
  fill: (cells: string[][]) => void;
}): JSX.Element {
  let host!: HTMLDivElement;
  let view!: EditorView;
  const run = (f: () => void) => (): boolean => (f(), true);
  /** An arrow at the edge of the words goes to the next cell; before it, it moves in them. */
  const edge = (forward: boolean) => (v: EditorView): boolean => {
    const { main } = v.state.selection;
    if (!main.empty || main.head !== (forward ? v.state.doc.length : 0)) return false;
    props.next(forward ? 1 : -1);
    return true;
  };
  const side = (right: boolean) => (v: EditorView): boolean => edge(right === (v.textDirectionAt(v.state.selection.main.head) === 0))(v);
  const line = (by: 1 | -1) => (v: EditorView): boolean => {
    const { main } = v.state.selection;
    const to = v.moveVertically(main, by > 0);
    const [here, there] = [v.coordsAtPos(main.head), v.coordsAtPos(to.head)];
    if (here && there && Math.abs(here.top - there.top) > 6) return false;
    props.down(by);
    return true;
  };

  onMount(() => {
    const extensions: Extension[] = [
      Prec.highest(
        keymap.of([
          { key: "Mod-z", run: () => undo(props.main), preventDefault: true },
          { key: "Mod-y", run: () => redo(props.main), preventDefault: true },
          { key: "Mod-Shift-z", run: () => redo(props.main), preventDefault: true },
          // Hints that are only being looked for do not take Esc: the first press leaves the table.
          { key: "Escape", run: (v) => completionStatus(v.state) !== "active" && (props.leave(), true) },
        ]),
      ),
      // Below the hints of a formula, which take the same keys while they are open.
      mathHints(props.around.file),
      Prec.high(
        keymap.of([
          { key: "Enter", run: run(props.enter), shift: run(() => props.down(-1)) },
          { key: "Tab", run: run(() => props.next(1)), shift: run(() => props.next(-1)) },
          { key: "Mod-Enter", run: run(props.leave) },
          { key: "ArrowUp", run: line(-1) },
          { key: "ArrowDown", run: line(1) },
          { key: "ArrowLeft", run: side(false) },
          { key: "ArrowRight", run: side(true) },
        ]),
      ),
      plainWords.of(true),
      seen(props.around.paper, showsSigns()),
      markdown({ base: markdownLanguage, extensions: [MathSyntax, WordsOnly], addKeymap: false }),
      keymap.of(defaultKeymap),
      EditorView.lineWrapping,
      placeholder(props.head ? t("notes.table_heading") : ""),
      EditorView.contentAttributes.of({ "aria-label": props.label, spellcheck: "true" }),
      // One line, whatever comes in.
      EditorState.transactionFilter.of((tr) => (tr.newDoc.lines > 1 ? [] : tr)),
      EditorView.domEventHandlers({
        paste: (e, v) => {
          const text = (e.clipboardData?.getData("text/plain") ?? "").replace(/\s+$/, "");
          const cells = sheetOf(text);
          if (cells) props.fill(cells);
          else if (/\n/.test(text)) v.dispatch(v.state.replaceSelection(text.replace(/\s*\n\s*/g, " ")), { userEvent: "input.paste" });
          else return false;
          e.preventDefault();
          return true;
        },
      }),
      watched,
      EditorView.updateListener.of((u) => {
        const typed = u.transactions.find((tr) => tr.docChanged && tr.annotation(Transaction.remote) !== true);
        if (typed) props.write(u.state.doc.toString(), typed.annotation(Transaction.userEvent));
      }),
    ];
    view = new EditorView({ parent: host, state: EditorState.create({ doc: props.words(), selection: { anchor: props.words().length }, extensions }) });
    const { x, y, formula } = props.place();
    view.focus();
    if (x !== undefined && y !== undefined) view.dispatch({ selection: { anchor: view.posAtCoords({ x, y }, false) } });
    view.dom.scrollIntoView({ block: "nearest", inline: "nearest" });
    if (formula !== undefined) requestAnimationFrame(() => view.dom.querySelectorAll<HTMLElement>(".cm-math-drawn")[formula]?.click());
    onCleanup(() => {
      unwatch(view);
      view.destroy();
    });
  });
  // The same cell chosen again (a menu closed, a column moved): it takes the keys back.
  createEffect(on(props.place, () => view.focus(), { defer: true }));
  // Undo, or the notes changed elsewhere.
  createEffect(
    on(
      props.words,
      (words) => {
        const doc = view.state.doc.toString();
        if (cellIn(cellOut(doc)) !== words) batch(() => view.dispatch({ changes: { from: 0, to: doc.length, insert: words }, selection: { anchor: Math.min(words.length, view.state.selection.main.head) }, annotations: Transaction.remote.of(true) }));
      },
      { defer: true },
    ),
  );
  return <div class="note-cell" ref={host} />;
}

// --- The notebook round it ---------------------------------------------------------------------

/** The tables of the notes, each written in its own cells. */
export function drawnTables(around: Around): Extension {
  const enterFrom = (view: EditorView, table: { from: number; to: number }, down: boolean): true => {
    enterTable(view, table.from, down ? { r: 0, c: 0 } : { r: Infinity, c: 0 });
    return true;
  };
  /** Up and down go into a table, and not over it. */
  const into = (down: boolean) => (view: EditorView): boolean => {
    const { main } = view.state.selection;
    if (!main.empty) return false;
    const goal = view.moveVertically(main, down).head;
    const found: { from: number; to: number }[] = [];
    view.state.field(field).drawn.between(Math.min(main.head, goal), Math.max(main.head, goal), (from, to) => {
      if (down ? from > main.head : to < main.head) found.push({ from, to });
    });
    const table = down ? found[0] : found[found.length - 1];
    return table ? enterFrom(view, table, down) : false;
  };
  /** At the edge of a line that a table stands beside: into it, and never one line with it. */
  const beside = (after: boolean, cut: boolean) => (view: EditorView): boolean => {
    const { state } = view;
    const { main } = state.selection;
    const line = state.doc.lineAt(main.head);
    if (!main.empty || main.head !== (after ? line.to : line.from)) return false;
    const table = after ? (line.to < state.doc.length ? tableAt(state, line.to + 1) : undefined) : line.from > 0 ? tableAt(state, line.from - 1) : undefined;
    if (!table || (after ? table.from !== line.to + 1 : table.to !== line.from - 1)) return false;
    const gone = cut && !line.text.trim() && (after || line.to < state.doc.length);
    if (gone) view.dispatch({ changes: after ? { from: line.from, to: line.to + 1 } : { from: line.from - 1, to: line.to }, userEvent: "delete" });
    enterTable(view, gone && after ? line.from : table.from, after ? { r: 0, c: 0 } : "last");
    return true;
  };
  const way = (right: boolean) => (view: EditorView): boolean => beside(right === (view.textDirectionAt(view.state.selection.main.head) === 0), false)(view);
  return [
    field.init((state) => ({ around, drawn: draw(state, around) })),
    // Before the keys that know only of words.
    Prec.highest(
      keymap.of([
        { key: "ArrowDown", run: into(true) },
        { key: "ArrowUp", run: into(false) },
        { key: "ArrowRight", run: way(true) },
        { key: "ArrowLeft", run: way(false) },
        { key: "Backspace", run: beside(false, true) },
        { key: "Delete", run: beside(true, true) },
      ]),
    ),
    // A cursor put on a table (a press below the last line) goes to the line after it.
    EditorState.transactionFilter.of((tr) => {
      const { main } = tr.newSelection;
      if (tr.docChanged || !tr.selection || !main.empty || !tr.isUserEvent("select")) return tr;
      const table = tableAt(tr.startState, main.head);
      if (!table) return tr;
      const { length } = tr.startState.doc;
      if (table.to === length) return [tr, { changes: { from: length, insert: "\n" }, selection: { anchor: length + 1 }, sequential: true }];
      return [tr, { selection: { anchor: main.head <= table.from && table.from > 0 && tr.startState.selection.main.head > table.to ? table.from - 1 : table.to + 1 }, sequential: true }];
    }),
  ];
}
