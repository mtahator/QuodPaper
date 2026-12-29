// A model changed the LaTeX of an equation and neither reading is proven: both are shown beside the
// picture, drawn, and the person picks (plan of 0.3.1, phase 3).

import type { BlobRef, Equation } from "@quodpaper/bindings";
import { Button, showToast, t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

import { bus } from "../host";
import { AsRead } from "./AsRead";
import { learnEquations } from "./enhance";

export function PickReading(props: { file: BlobRef; equation: Equation; scale: number; onDone: (e: Equation) => void }): JSX.Element {
  const first = (): string => (props.equation.corrected ? props.equation.other : props.equation.latex) ?? "";
  const after = (): string => (props.equation.corrected ? props.equation.latex : props.equation.other) ?? "";
  const pick = (useFirst: boolean): void => {
    void bus("document.pick_equation", { file: props.file, object: { page: props.equation.page, id: props.equation.object.id }, first: useFirst }).then((e) => (props.onDone(e), void learnEquations(props.file).catch(() => undefined)), (e: unknown) => showToast(String((e as Error).message ?? e)));
  };
  const Reading = (p: { name: string; latex: string; first: boolean }): JSX.Element => {
    const used = (): boolean => !!props.equation.corrected !== p.first;
    const settled = (): boolean => used() && !!(props.equation.picked || props.equation.confirmed);
    return (
      <div class="reading" data-used={used()}>
        <span class="muted small">
          {p.name}
          <Show when={used() && !settled()}> · {t("enhance.picked")}</Show>
        </span>
        <AsRead latex={p.latex} scale={props.scale} />
        <Button variant="quiet" icon={settled() ? "check" : undefined} disabled={settled()} onClick={() => pick(p.first)}>
          {t(settled() ? "enhance.picked" : "enhance.pick")}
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
