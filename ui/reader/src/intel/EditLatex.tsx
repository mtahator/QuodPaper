// The LaTeX of an equation, corrected by hand in its card (ADR-019): typed under the picture of the
// page and drawn while typing. The engine proves it as it proves any reading; what is not proven is
// kept all the same, and no model changes it.

import type { BlobRef, Equation } from "@quodpaper/bindings";
import { Button, t } from "@quodpaper/kit";
import { type JSX, Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";

import { bus } from "../host";
import { AsRead } from "./AsRead";
import { learnEquations } from "./enhance";
import { setTypedLatex } from "./state";

/** Drawn this long after the last key. */
const PAUSE = 150;

export function EditLatex(props: { file: BlobRef; equation: Equation; scale: number; onDone: (e: Equation | null) => void }): JSX.Element {
  let box!: HTMLTextAreaElement;
  const before = props.equation.latex ?? "";
  const [text, setText] = createSignal(before);
  const [shown, setShown] = createSignal(before);
  const [busy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal<string | null>(null);
  const changed = (): boolean => text().trim() !== before.trim();
  createEffect(() => {
    const now = text();
    const id = window.setTimeout(() => setShown(now), PAUSE);
    onCleanup(() => window.clearTimeout(id));
  });
  // A press beside the card does not throw away what was typed.
  createEffect(() => setTypedLatex(changed()));
  onCleanup(() => setTypedLatex(false));
  onMount(() => window.setTimeout(() => box.isConnected && box.focus({ preventScroll: true }), 30));

  const keep = async (latex: string | null): Promise<void> => {
    if (busy()) return;
    setBusy(true);
    setFailed(null);
    try {
      const e = await bus("document.edit_equation", { file: props.file, object: { page: props.equation.page, id: props.equation.object.id }, latex });
      void learnEquations(props.file).catch(() => undefined);
      props.onDone(e);
    } catch (e) {
      setFailed(t("edit.failed", { reason: String((e as Error).message ?? e) }));
      setBusy(false);
    }
  };
  const save = (): void => void (changed() && text().trim() && keep(text()));

  return (
    <div class="edit-latex">
      <figure class="compared" data-side="read">
        <figcaption class="muted small">{t("edit.drawn")}</figcaption>
        <Show when={shown().trim()} fallback={<p class="muted small not-drawn">{t("edit.empty")}</p>}>
          <AsRead latex={shown()} scale={props.scale} typed />
        </Show>
      </figure>
      <label class="edit-latex-text">
        <span class="muted small">{t("intel.latex")}</span>
        <textarea
          ref={box}
          class="ep-input"
          rows={4}
          spellcheck={false}
          dir="ltr"
          value={text()}
          readOnly={busy()}
          onInput={(e) => setText(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && e.ctrlKey) (e.preventDefault(), save());
            if (e.key === "Escape" && changed()) e.stopPropagation();
          }}
        />
      </label>
      <div class="row">
        <Button variant="primary" disabled={busy() || !changed() || !text().trim()} onClick={save}>
          {t("common.save")}
        </Button>
        <Button disabled={busy()} onClick={() => props.onDone(null)}>
          {t("common.cancel")}
        </Button>
        <Show when={props.equation.edited}>
          <Button variant="quiet" icon="undo-2" disabled={busy()} onClick={() => void keep(null)}>
            {t("edit.back")}
          </Button>
        </Show>
      </div>
      <Show when={busy()}>
        <p class="muted small" role="status">
          {t("edit.checking")}
        </p>
      </Show>
      <Show when={failed()}>{(why) => <p class="error small">{why()}</p>}</Show>
    </div>
  );
}
