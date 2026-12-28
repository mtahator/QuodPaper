// A reading of an equation, drawn so that a person who does not read LaTeX can compare it with the
// page. The app's own MathML, as everywhere on screen; KaTeX is for the engine's check only (ADR-019).

import type { DocObject } from "@quodpaper/bindings";
import { Skeleton, t } from "@quodpaper/kit";
import { type JSX, Show, createEffect, createResource, onCleanup } from "solid-js";

import { bus } from "../host";

/** Width of the card's inside, and the most a pixel of the page is enlarged there. */
const INSIDE = 392;
const MOST = 2;

/** Pixels in the card for one point of the page. */
export const enlarged = (r: DocObject["rect"]): number => Math.min(MOST, INSIDE / Math.max(1, r.x1 - r.x0));

/** `typed`: its source is in a text box beside it, so it is not written again when it cannot be drawn. */
export function AsRead(p: { latex: string; scale: number; typed?: boolean }): JSX.Element {
  const [drawn] = createResource(
    () => p.latex,
    async (latex) => {
      const d = (await bus("understanding.math_markup", { formulas: [{ latex, display: true }] }).catch(() => null))?.drawn[0];
      // With a command it does not know, the drawing would not be the formula.
      return { mathml: d && d.unknown.length === 0 ? d.mathml : null };
    },
  );
  return (
    <Show when={drawn.latest} fallback={<Skeleton lines={1} />}>
      {(d) => (
        <Show when={d().mathml} fallback={p.typed ? <p class="small not-drawn">{t("edit.not_drawn")}</p> : <NotDrawn latex={p.latex} />}>
          {(m) => <Drawn mathml={m()} scale={p.scale} />}
        </Show>
      )}
    </Show>
  );
}

function NotDrawn(p: { latex: string }): JSX.Element {
  return (
    <>
      <p class="small not-drawn">{t("enhance.not_drawn")}</p>
      <pre class="latex">{p.latex}</pre>
    </>
  );
}

function Drawn(p: { mathml: string; scale: number }): JSX.Element {
  let box!: HTMLDivElement;
  // Letters as large as those of the picture (a paper is set in about 10 points), or smaller when
  // the line would not fit.
  const size = (): number => Math.max(13, 10 * p.scale);
  createEffect(() => {
    void p.mathml;
    const fit = (): void => {
      box.style.fontSize = `${size()}px`;
      if (box.scrollWidth > box.clientWidth) box.style.fontSize = `${Math.max(11, Math.floor((size() * box.clientWidth) / box.scrollWidth))}px`;
    };
    const frame = requestAnimationFrame(fit);
    onCleanup(() => cancelAnimationFrame(frame));
  });
  // The engine's MathML: its text is escaped there, and it holds no links or scripts.
  return <div class="reading-drawn" ref={box} style={{ "font-size": `${size()}px` }} innerHTML={p.mathml} />;
}
