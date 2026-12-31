// The paper's notebook (P1.MD.NOTE.2–3, guideline §10.2): Markdown is what is kept, saved as you
// type; what is seen is formatted (`live.ts`), and a person who never met Markdown writes with the
// buttons above it (`NotesBar.tsx`).

import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { languages } from "@codemirror/language-data";
import { Compartment, EditorState, Prec } from "@codemirror/state";
import { EditorView, keymap, placeholder } from "@codemirror/view";
import type { BlobRef } from "@quodpaper/bindings";
import { t } from "@quodpaper/kit";
import { type JSX, createEffect, on, onCleanup, onMount } from "solid-js";

import { MathSyntax, TableEnd, Underlined } from "../text/syntax";
import { sheetOf, tableText } from "../text/table";
import { continuing, startContinue } from "./continue";
import { ownLines } from "./format";
import { chipFor, seen } from "./live";
import { mathHints } from "./math";
import { edit, flush, notesOf, quotes } from "./state";
import { drawnTables } from "./tables";
import { showsSigns, unwatch, watched } from "./target";

/** The open editors, so the panel's Continue button reaches the one of its paper. */
const editors = new Map<string, { view: EditorView; file?: BlobRef }>();

/** The notebook of a paper, when it is open. */
export const editorOf = (paper: string): EditorView | undefined => editors.get(paper)?.view;

/** Continue the notes of a paper at the cursor (the sparkles button). */
export function continueNotesOf(paper: string): void {
  const e = editors.get(paper);
  if (!e) return;
  e.view.focus();
  startContinue(e.view, e.file);
}

export function NotesEditor(props: { paper: string; file?: BlobRef }): JSX.Element {
  let host!: HTMLDivElement;
  let view: EditorView | undefined;
  const look = new Compartment();

  onMount(() => {
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: notesOf(props.paper)?.text ?? "",
        extensions: [
          history(),
          keymap.of([...historyKeymap, ...defaultKeymap]),
          markdown({ base: markdownLanguage, codeLanguages: languages, extensions: [MathSyntax, TableEnd, Underlined], addKeymap: false }),
          look.of(seen(props.paper, showsSigns())),
          // The keys of the Markdown language come after ours, which know what is hidden.
          Prec.high(keymap.of(markdownKeymap)),
          drawnTables({ paper: props.paper, file: props.file, chip: (label, href) => chipFor(props.paper, label, href) }),
          watched,
          // Cells of a spreadsheet come in as a table.
          EditorView.domEventHandlers({
            paste: (e, v) => {
              const rows = sheetOf(e.clipboardData?.getData("text/plain") ?? "");
              if (!rows || rows.length < 2 || !v.state.selection.main.empty) return false;
              e.preventDefault();
              v.dispatch(ownLines(v.state, `${tableText({ rows, sides: rows[0]?.map(() => "" as const) ?? [] })}`).spec);
              return true;
            },
          }),
          EditorView.lineWrapping,
          placeholder(t("notes.empty")),
          mathHints(props.file),
          continuing(() => props.file),
          EditorView.contentAttributes.of({ "aria-label": t("notes.editor"), spellcheck: "true" }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) edit(props.paper, u.state.doc.toString());
          }),
        ],
      }),
    });
    editors.set(props.paper, { view, file: props.file });
    onCleanup(() => {
      if (editors.get(props.paper)?.view === view) editors.delete(props.paper);
      void flush(props.paper);
      if (view) unwatch(view);
      view?.destroy();
    });
  });

  createEffect(on(showsSigns, (signs) => view?.dispatch({ effects: look.reconfigure(seen(props.paper, signs)) }), { defer: true }));

  // Text loaded or changed elsewhere (another window) while nothing is being typed here.
  createEffect(() => {
    const e = notesOf(props.paper);
    if (!view || !e || e.dirty) return;
    const doc = view.state.doc.toString();
    if (doc !== e.text) view.dispatch({ changes: { from: 0, to: doc.length, insert: e.text } });
  });

  // "Add to notes": take the quotes waiting for this paper (one may have opened the panel) and
  // insert them at the cursor (or at the end), then show them. Taken quotes are gone, so this
  // editor opened again does not add them a second time.
  createEffect(
    on(quotes.added, () => {
      const text = view ? quotes.take(props.paper).join("") : "";
      if (!view || !text) return;
      const sel = view.state.selection.main;
      const at = view.hasFocus ? sel.head : view.state.doc.length;
      const before = at > 0 && view.state.doc.sliceString(at - 1, at) !== "\n" ? "\n\n" : "";
      const insert = before + text;
      view.dispatch({ changes: { from: at, insert }, selection: { anchor: at + insert.length }, scrollIntoView: true });
      view.focus();
    }),
  );

  return <div class="notes-editor" ref={host} />;
}
