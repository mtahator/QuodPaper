// The writing buttons of the notes (design `docs/design/notes-writing.md` §10): all that can be
// written, by pressing. They show what the words at the cursor are, and act on the notebook or on the
// cell of a table being written. In a narrow panel the last ones go into More.

import { redo, undo } from "@codemirror/commands";
import type { EditorView } from "@codemirror/view";
import { Icon, IconButton, type IconName, type MenuItem, density, foldToFit, openMenu, openedMenu, t } from "@quodpaper/kit";
import { For, type JSX, Show } from "solid-js";

import { type Kind, type Mark, linkAt, nowAt, ownLines, setKind, toggle, toggleQuote } from "./format";
import { setCard, openFormula, showSigns, showsSigns, target } from "./target";
import { formulasIn } from "./writing";

const HEADS: Kind[] = ["h1", "h2", "h3", "text"];
const LISTS: { kind: "bullet" | "number" | "task"; icon: IconName }[] = [
  { kind: "bullet", icon: "list" },
  { kind: "number", icon: "list-ordered" },
  { kind: "task", icon: "list-checks" },
];
/** How many steps of folding there are (see `foldToFit`). */
const STEPS = 5;

export function NotesBar(props: { main: () => EditorView | undefined }): JSX.Element {
  const view = (): EditorView | undefined => (target()?.view.dom.isConnected ? target()?.view : props.main());
  const now = (): ReturnType<typeof nowAt> => target() ?? { kind: "text", quote: false, marks: [], link: false, code: false };
  const cell = (): boolean => target()?.cell === true;
  /** Lines of a kind, and pieces with lines of their own, are not for a cell or for code. */
  const noLines = (): boolean => cell() || now().code;
  const act = (f: (v: EditorView) => unknown): void => {
    const v = view();
    if (!v) return;
    v.focus();
    f(v);
  };

  const formula = (e: { currentTarget: HTMLElement } | HTMLElement): void =>
    act((v) => {
      const { from, to } = v.state.selection.main;
      const line = v.state.doc.lineAt(from);
      // One that the cursor stands beside is the one meant.
      const near = from === to ? formulasIn(line.text).find((f) => line.from + f.from <= from && line.from + f.to >= from) : undefined;
      const at = ("currentTarget" in e ? e.currentTarget : e).getBoundingClientRect();
      if (near) return openFormula(v, line.from + near.from, line.from + near.to, at);
      const old = v.state.sliceDoc(from, to);
      const one = old.includes("\n") ? "" : old;
      setCard({ kind: "formula", view: v, at, from: one ? from : to, old: one, latex: one.replaceAll("$", ""), own: !cell() && !line.text.trim() });
    });
  const link = (el: HTMLElement): void =>
    act((v) => {
      const at = el.getBoundingClientRect();
      const there = linkAt(v.state);
      if (there) return setCard({ kind: "link", view: v, at, from: there.from, old: v.state.sliceDoc(there.from, there.to), words: there.words, address: there.address });
      const { from, to } = v.state.selection.main;
      const old = v.state.sliceDoc(from, to);
      const one = old.includes("\n") ? "" : old;
      setCard({ kind: "link", view: v, at, from: one ? from : to, old: one, words: one, address: "" });
    });
  const table = (el: HTMLElement): void => act((v) => setCard({ kind: "table", view: v, at: el.getBoundingClientRect() }));
  const code = (): void => act((v) => v.dispatch(ownLines(v.state, "```python\n\n```", 10).spec));
  const across = (): void => act((v) => v.dispatch(ownLines(v.state, "---\n").spec));
  // A cell has no history of its own: the notebook's knows its changes.
  const step = (f: typeof undo): void => {
    const main = props.main();
    if (main) f(main);
    view()?.focus();
  };

  const fold = foldToFit("width", () => STEPS, density);
  const shown = (from: number): boolean => fold.step() < from;
  let more!: HTMLButtonElement;
  const folded = (): MenuItem[] => {
    const f = fold.step();
    const mark = (m: Mark): MenuItem => ({ label: t(`notes.mark.${m}`), icon: m === "strike" ? "strikethrough" : "code", checked: now().marks.includes(m), disabled: now().code, run: () => act(toggle(m)) });
    const groups: MenuItem[][] = [
      f >= 5 ? LISTS.slice(1).map((l) => ({ label: t(`notes.style.${l.kind}`), icon: l.icon, checked: now().kind === l.kind, disabled: noLines(), run: () => act(setKind(l.kind)) })) : [],
      f >= 4 ? [{ label: t("notes.link"), icon: "link", disabled: now().code, run: () => link(more) }] : [],
      f >= 3 ? [{ label: t("notes.quote"), icon: "quote", checked: now().quote, disabled: noLines(), run: () => act(toggleQuote) }, { label: t("notes.code_block"), icon: "square-code", disabled: noLines(), run: code }] : [],
      f >= 2 ? [mark("strike"), mark("code")] : [],
      [{ label: t("notes.across"), icon: "separator-horizontal", disabled: noLines(), run: across }],
      f >= 1 ? [{ label: t("notes.undo"), icon: "undo-2", shortcut: "Ctrl+Z", run: () => step(undo) }, { label: t("notes.redo"), icon: "redo-2", shortcut: "Ctrl+Y", run: () => step(redo) }] : [],
      [{ label: t("notes.show_signs"), checked: showsSigns(), run: () => (showSigns(!showsSigns()), act(() => {})) }],
    ];
    return groups.filter((g) => g.length).flatMap((g, i) => (i ? [{ separator: true } as MenuItem, ...g] : g));
  };

  const Letter = (p: { mark: Mark; letter: string; shortcut?: string }): JSX.Element => (
    <button type="button" class="ep-icon-button notes-letter" data-size="sm" data-letter={p.mark} aria-label={t(`notes.mark.${p.mark}`)} data-tip={p.shortcut ? `${t(`notes.mark.${p.mark}`)} (${p.shortcut})` : t(`notes.mark.${p.mark}`)} aria-pressed={now().marks.includes(p.mark)} disabled={now().code} onClick={() => act(toggle(p.mark))}>
      <span aria-hidden="true">{p.letter}</span>
    </button>
  );
  const style = (): Kind => (HEADS.includes(now().kind) ? now().kind : "text");

  return (
    // A press takes nothing away from the words: the cursor and the selection stay.
    <div class="notes-bar" role="toolbar" aria-label={t("notes.bar")} ref={fold.ref} onMouseDown={(e) => e.preventDefault()}>
      <button
        type="button"
        class="notes-style"
        aria-haspopup="menu"
        aria-expanded={openedMenu() === t("notes.style", { name: t(`notes.style.${style()}`) })}
        aria-label={t("notes.style", { name: t(`notes.style.${style()}`) })}
        disabled={noLines()}
        onClick={(e) =>
          openMenu(
            t("notes.style", { name: t(`notes.style.${style()}`) }),
            HEADS.map((k) => ({ label: t(`notes.style.${k}`), checked: style() === k, run: () => style() !== k && act(setKind(k)) })),
            e.currentTarget.getBoundingClientRect(),
          )
        }
      >
        <span>{t(`notes.style.${style()}`)}</span>
        <Icon name="chevron-down" size={12} />
      </button>
      <Letter mark="bold" letter="B" shortcut="Ctrl+B" />
      <Letter mark="italic" letter="I" shortcut="Ctrl+I" />
      <Show when={shown(2)}>
        <Letter mark="strike" letter="S" />
        <IconButton icon="code" size="sm" label={t("notes.mark.code")} pressed={now().marks.includes("code")} disabled={now().code} onClick={() => act(toggle("code"))} />
      </Show>
      <span class="notes-bar-gap" />
      <For each={LISTS}>
        {(l, i) => (
          <Show when={i() === 0 || shown(5)}>
            <IconButton icon={l.icon} size="sm" label={t(`notes.style.${l.kind}`)} pressed={now().kind === l.kind} disabled={noLines()} onClick={() => act(setKind(l.kind))} />
          </Show>
        )}
      </For>
      <Show when={shown(3)}>
        <IconButton icon="quote" size="sm" label={t("notes.quote")} pressed={now().quote} disabled={noLines()} onClick={() => act(toggleQuote)} />
      </Show>
      <span class="notes-bar-gap" />
      <IconButton icon="table" size="sm" label={t("notes.table")} disabled={noLines()} onClick={(e) => table(e.currentTarget)} />
      <IconButton icon="sigma" size="sm" label={t("notes.formula")} disabled={now().code} onClick={formula} />
      <Show when={shown(4)}>
        <IconButton icon="link" size="sm" label={t("notes.link")} pressed={now().link} disabled={now().code} onClick={(e) => link(e.currentTarget)} />
      </Show>
      <Show when={shown(3)}>
        <IconButton icon="square-code" size="sm" label={t("notes.code_block")} disabled={noLines()} onClick={code} />
      </Show>
      <span class="ep-spacer" />
      <Show when={shown(1)}>
        <IconButton icon="undo-2" size="sm" label={t("notes.undo")} shortcut="Ctrl+Z" onClick={() => step(undo)} />
        <IconButton icon="redo-2" size="sm" label={t("notes.redo")} shortcut="Ctrl+Y" onClick={() => step(redo)} />
      </Show>
      <IconButton icon="ellipsis" size="sm" label={t("notes.more_writing")} aria-haspopup="menu" ref={(el: HTMLButtonElement) => (more = el)} onClick={(e) => openMenu(t("notes.more_writing"), folded(), e.currentTarget.getBoundingClientRect())} />
    </div>
  );
}
