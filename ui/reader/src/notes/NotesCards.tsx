// The cards over the notes (design `docs/design/notes-writing.md` §10): a formula from pieces to
// press, drawn as it is written; a link; the size of a new table. What was written is kept however
// the card is closed, as one change; only Delete takes it away.

import type { BlobRef } from "@quodpaper/bindings";
import { Button, Popover, Segmented, t } from "@quodpaper/kit";
import { For, type JSX, Match, Show, Switch, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { Formula } from "../text/RichText";
import { emptyTable } from "../text/table";
import { linkText, ownLines, plainWords } from "./format";
import { paperSymbols } from "./math";
import { insertTable } from "./tables";
import { type Card, card, setCard } from "./target";

type Of<K extends Card["kind"]> = Extract<Card, { kind: K }>;

/** Put this in place of what the card was opened on; nothing takes it away. */
function put(c: Of<"formula"> | Of<"link">, text: string | null, own = false): void {
  const { view } = c;
  if (!view.dom.isConnected) return;
  const { state } = view;
  if (text !== null && own && !c.old && !state.facet(plainWords)) view.dispatch(ownLines(state, text).spec);
  else {
    // The notes may have changed while the card was open.
    const from = !c.old || state.sliceDoc(c.from, c.from + c.old.length) === c.old ? c.from : state.doc.toString().indexOf(c.old);
    if (from >= 0 && text !== c.old && (text || c.old)) {
      view.dispatch({ changes: { from, to: from + c.old.length, insert: text ?? "" }, selection: { anchor: from + (text?.length ?? 0) }, userEvent: "input", scrollIntoView: true });
    }
  }
  view.focus();
}

function Frame(props: { of: Card; title: string; wide: number; high: number; close: () => void; onDelete?: () => void; children: JSX.Element }): JSX.Element {
  let box: HTMLDivElement | undefined;
  return (
    <Popover
      class="notes-card ep-card"
      role="dialog"
      aria-label={props.title}
      anchor={props.of.at}
      size={{ w: Math.min(props.wide, window.innerWidth - 16), h: props.high }}
      sized
      where={{ prefer: ["below", "above"] }}
      dismiss={{ close: props.close, inside: (el) => !!box?.contains(el) }}
      ref={(el) => (box = el)}
    >
      <div class="notes-card-head">
        <strong>{props.title}</strong>
        <span class="ep-spacer" />
        <Show when={props.onDelete}>{(f) => <Button variant="quiet" onClick={() => f()()}>{t("notes.delete")}</Button>}</Show>
        <Button variant="primary" onClick={() => props.close()}>
          {t("notes.done")}
        </Button>
      </div>
      {props.children}
    </Popover>
  );
}

/** A place in a piece that is still to be filled. */
const HOLE = "□";
interface Piece {
  name: string;
  show: string;
  put: string;
}
const SHAPES: Piece[] = [
  { name: "Fraction", show: "\\frac{a}{b}", put: "\\frac{□}{□}" },
  { name: "Power", show: "x^{n}", put: "^{□}" },
  { name: "Index", show: "x_{i}", put: "_{□}" },
  { name: "Root", show: "\\sqrt{x}", put: "\\sqrt{□}" },
  { name: "Sum", show: "\\sum_{i}^{n}", put: "\\sum_{□}^{□} □" },
  { name: "Integral", show: "\\int_{a}^{b}", put: "\\int_{□}^{□} □\\,dx" },
  { name: "Limit", show: "\\lim", put: "\\lim_{□ \\to □} □" },
  { name: "Brackets", show: "\\left(x\\right)", put: "\\left(□\\right)" },
  { name: "Hat", show: "\\hat{x}", put: "\\hat{□}" },
  { name: "Vector", show: "\\vec{x}", put: "\\vec{□}" },
  { name: "Derivative", show: "\\frac{\\partial f}{\\partial x}", put: "\\frac{\\partial □}{\\partial □}" },
  { name: "Matrix", show: "\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}", put: "\\begin{pmatrix}□ & □\\\\ □ & □\\end{pmatrix}" },
];
const signs = (all: string): Piece[] => all.split(" ").map((s) => ({ name: s.slice(1), show: s, put: `${s} ` }));
const PIECES = {
  shapes: SHAPES,
  signs: signs("\\times \\cdot \\pm \\leq \\geq \\neq \\approx \\sim \\propto \\infty \\partial \\nabla \\in \\subset \\cup \\cap \\to \\Rightarrow"),
  letters: signs("\\alpha \\beta \\gamma \\delta \\epsilon \\theta \\lambda \\mu \\pi \\rho \\sigma \\tau \\phi \\psi \\omega \\Delta \\Sigma \\Omega"),
};
type Group = keyof typeof PIECES | "paper";

function FormulaCard(props: { of: Of<"formula">; file?: BlobRef }): JSX.Element {
  let text!: HTMLTextAreaElement;
  const [latex, setLatex] = createSignal(props.of.latex);
  const [own, setOwn] = createSignal(props.of.own);
  const [group, setGroup] = createSignal<Group>("shapes");
  const [symbols] = createResource(() => paperSymbols(props.file));
  const cell = props.of.view.state.facet(plainWords);
  const written = (): string => latex().replaceAll(HOLE, "").replaceAll("$", "").replace(/\s*\n\s*/g, " ").trim();
  let gone = false;
  const close = (): void => {
    if (gone) return;
    gone = true;
    setCard(null);
    const mark = own() ? "$$" : "$";
    put(props.of, written() ? `${mark}${written()}${mark}` : null, own());
  };
  const drop = (): void => {
    gone = true;
    setCard(null);
    put(props.of, null);
  };
  const next = (from: number): boolean => {
    const i = [text.value.indexOf(HOLE, from), text.value.indexOf(HOLE)].find((x) => x >= 0);
    if (i === undefined) return false;
    text.focus();
    text.setSelectionRange(i, i + 1);
    return true;
  };
  const press = (piece: string): void => {
    const [from, to] = [text.selectionStart, text.selectionEnd];
    // What was chosen goes into the first place of the piece.
    const old = text.value.slice(from, to).replaceAll(HOLE, "");
    const made = old ? (piece.includes(HOLE) ? piece.replace(HOLE, old) : old + piece) : piece;
    text.setRangeText(made, from, to, "end");
    setLatex(text.value);
    if (!made.includes(HOLE) || !next(from)) text.focus();
  };
  onMount(() => (text.focus(), text.setSelectionRange(text.value.length, text.value.length)));
  const groups = (): { value: Group; label: string }[] => [
    { value: "shapes", label: t("notes.formula_shapes") },
    { value: "signs", label: t("notes.formula_signs") },
    { value: "letters", label: t("notes.formula_letters") },
    ...(symbols()?.length ? [{ value: "paper" as const, label: t("notes.formula_paper") }] : []),
  ];
  const pieces = (): Piece[] => {
    const g = group();
    return g === "paper" ? (symbols() ?? []).slice(0, 24).map((s) => ({ name: `${s.about} · ${t("notes.page", { page: s.page ?? 1 })}`, show: s.latex, put: `${s.latex} ` })) : PIECES[g];
  };
  return (
    <Frame of={props.of} title={t("notes.formula")} wide={380} high={380} close={close} onDelete={props.of.old ? drop : undefined}>
      <div class="notes-formula-show">
        <Show when={latex().trim()} fallback={<span class="muted small">{t("notes.formula_empty")}</span>}>
          <Formula latex={latex().replaceAll(HOLE, "\\square ").replaceAll("$", "").replace(/\n/g, " ")} display />
        </Show>
      </div>
      <div class="notes-formula-pieces" onMouseDown={(e) => e.preventDefault()}>
        <Segmented wide label={t("notes.formula_pieces")} value={group()} options={groups()} onChange={setGroup} />
        <div class="notes-pieces">
          <For each={pieces()}>
            {(p) => (
              <button type="button" aria-label={p.name} data-tip={p.name} onClick={() => press(p.put)}>
                <Formula latex={p.show} display={false} />
              </button>
            )}
          </For>
        </div>
      </div>
      <textarea
        class="ep-input notes-formula-text"
        rows="2"
        dir="ltr"
        aria-label={t("notes.formula_text")}
        placeholder="E = mc^2"
        spellcheck={false}
        ref={text}
        value={latex()}
        onInput={(e) => setLatex(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing) (e.preventDefault(), close());
          else if (e.key === "Tab" && !e.shiftKey && next(text.selectionEnd)) e.preventDefault();
        }}
      />
      <div class="notes-card-foot">
        <Show when={!cell}>
          <Segmented label={t("notes.formula_where")} value={own() ? "own" : "in"} options={[{ value: "in", label: t("notes.formula_in") }, { value: "own", label: t("notes.formula_own") }]} onChange={(v) => setOwn(v === "own")} />
        </Show>
        <span class="ep-spacer" />
        <Show when={latex().includes(HOLE)}>
          <Button variant="quiet" icon="arrow-right" onClick={() => next(text.selectionEnd)}>
            {t("notes.formula_next")}
          </Button>
        </Show>
      </div>
    </Frame>
  );
}

function LinkCard(props: { of: Of<"link"> }): JSX.Element {
  let first!: HTMLInputElement;
  const [words, setWords] = createSignal(props.of.words);
  const [address, setAddress] = createSignal(props.of.address);
  const [wrong, setWrong] = createSignal(false);
  const linked = props.of.address !== "";
  const close = (asked: boolean): void => {
    const made = linkText(words(), address());
    if (!made && address().trim() && asked) return void setWrong(true);
    setCard(null);
    if (made) put(props.of, made);
    else props.of.view.focus();
  };
  onMount(() => first.focus());
  const key = (e: KeyboardEvent): void => {
    if (e.key === "Enter" && !e.isComposing) (e.preventDefault(), close(true));
  };
  return (
    <Frame of={props.of} title={t("notes.link")} wide={340} high={170} close={() => close(true)} onDelete={linked ? () => (setCard(null), put(props.of, words())) : undefined}>
      <label class="notes-field">
        <span class="muted small">{t("notes.link_address")}</span>
        <input class="ep-input" dir="ltr" placeholder="https://" spellcheck={false} aria-invalid={wrong()} ref={first} value={address()} onInput={(e) => (setWrong(false), setAddress(e.currentTarget.value))} onKeyDown={key} />
      </label>
      <Show when={wrong()}>
        <p class="error small" role="alert">
          {t("notes.link_wrong")} <button type="button" class="notes-plain" onClick={() => close(false)}>{t("notes.no_link")}</button>
        </p>
      </Show>
      <label class="notes-field">
        <span class="muted small">{t("notes.link_words")}</span>
        <input class="ep-input" dir="auto" value={words()} onInput={(e) => setWords(e.currentTarget.value)} onKeyDown={key} />
      </label>
    </Frame>
  );
}

const [ROWS, COLUMNS] = [6, 6];

/** The size of a new table: the squares it will have. */
function TableCard(props: { of: Of<"table"> }): JSX.Element {
  let box: HTMLDivElement | undefined;
  let squares!: HTMLDivElement;
  const [size, setSize] = createSignal({ r: 3, c: 3 });
  const pick = (): void => {
    setCard(null);
    insertTable(props.of.view, emptyTable(size().r, size().c));
  };
  onMount(() => squares.focus());
  const key = (e: KeyboardEvent): void => {
    const by = { ArrowRight: [0, 1], ArrowLeft: [0, -1], ArrowDown: [1, 0], ArrowUp: [-1, 0] }[e.key];
    if (by) setSize((s) => ({ r: Math.min(ROWS, Math.max(1, s.r + (by[0] ?? 0))), c: Math.min(COLUMNS, Math.max(1, s.c + (by[1] ?? 0))) }));
    else if (e.key === "Enter" || e.key === " ") pick();
    else return;
    e.preventDefault();
  };
  return (
    <Popover class="notes-card notes-size ep-card" role="dialog" aria-label={t("notes.table_pick")} anchor={props.of.at} size={{ w: 184, h: 210 }} where={{ prefer: ["below", "above"] }} dismiss={{ close: () => (setCard(null), props.of.view.focus()), inside: (el) => !!box?.contains(el) }} ref={(el) => (box = el)}>
      <div class="notes-squares" tabindex="0" role="group" aria-label={t("notes.table_pick")} ref={squares} onKeyDown={key} onClick={pick}>
        <For each={Array.from({ length: ROWS * COLUMNS }, (_, i) => ({ r: Math.floor(i / COLUMNS) + 1, c: (i % COLUMNS) + 1 }))}>
          {(s) => <span data-on={s.r <= size().r && s.c <= size().c ? "" : undefined} data-head={s.r === 1 ? "" : undefined} onPointerEnter={() => setSize(s)} />}
        </For>
      </div>
      <span class="muted small" aria-live="polite">
        {t("notes.table_size", { rows: size().r, columns: size().c })}
      </span>
    </Popover>
  );
}

/** The card that is open, if one is. */
export function NotesCards(props: { file?: BlobRef }): JSX.Element {
  onCleanup(() => setCard(null));
  return (
    <Show when={card()} keyed>
      {(c) => (
        <Switch>
          <Match when={c.kind === "formula" && c}>{(f) => <FormulaCard of={f()} file={props.file} />}</Match>
          <Match when={c.kind === "link" && c}>{(l) => <LinkCard of={l()} />}</Match>
          <Match when={c.kind === "table" && c}>{(x) => <TableCard of={x()} />}</Match>
        </Switch>
      )}
    </Show>
  );
}
