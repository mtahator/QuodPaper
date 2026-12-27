// A model changed the LaTeX of an equation and neither reading is proven: both are shown beside the
// picture, drawn as they would print, and the person picks (plan of 0.3.1, phase 3).

import type { BlobRef, Equation } from "@quodpaper/bindings";
import { Button, showToast, t } from "@quodpaper/kit";
import { type JSX, Show, createResource } from "solid-js";

import { bus } from "../host";
import { learnEquations } from "./enhance";
import { formulaHtml } from "./formula-drawing";

export function PickReading(props: { file: BlobRef; equation: Equation; onDone: (e: Equation) => void }): JSX.Element {
  const first = (): string => (props.equation.corrected ? props.equation.other : props.equation.latex) ?? "";
  const after = (): string => (props.equation.corrected ? props.equation.latex : props.equation.other) ?? "";
  const pick = (useFirst: boolean): void => {
    void bus("document.pick_equation", { file: props.file, object: { page: props.equation.page, id: props.equation.object.id }, first: useFirst }).then((e) => (props.onDone(e), void learnEquations(props.file).catch(() => undefined)), (e: unknown) => showToast(String((e as Error).message ?? e)));
  };
  const Reading = (p: { name: string; latex: string; first: boolean }): JSX.Element => {
    const used = (): boolean => !!props.equation.picked && props.equation.corrected !== p.first;
    return (
      <div class="reading" data-used={used()}>
        <span class="muted small">{p.name}</span>
        <Drawn latex={p.latex} />
        <Button variant="quiet" icon={used() ? "check" : undefined} disabled={used()} onClick={() => pick(p.first)}>
          {t(used() ? "enhance.picked" : "enhance.pick")}
        </Button>
      </div>
    );
  };
  return (
    <div class="pick-reading">
      <p class="small">{t("enhance.pick_why")}</p>
      <Reading name={t("enhance.before")} latex={first()} first />
      <Reading name={t("enhance.after")} latex={after()} first={false} />
    </div>
  );
}

function Drawn(p: { latex: string }): JSX.Element {
  const [html] = createResource(
    () => p.latex,
    (l) => formulaHtml(l).catch(() => null),
  );
  return (
    <Show when={html()} fallback={<pre class="latex">{p.latex}</pre>}>
      {/* KaTeX's own markup of a formula; `trust` is off, so it holds no links and no HTML of the paper. */}
      {(h) => <div class="reading-drawn" title={p.latex} innerHTML={h()} />}
    </Show>
  );
}
