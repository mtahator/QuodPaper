// A row or a column of tools in a small window (design language §17.21): its groups fold, one after
// the other, into a button with a list, as many as it takes for the rest to have room.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

/** The first step that fits. `need(n)` measures the room step `n` takes; the last step is taken
 *  when none fits. */
export function firstFit(steps: number, room: number, need: (n: number) => number): number {
  for (let n = 0; n < steps; n++) if (need(n) <= room) return n;
  return steps;
}

const px = (v: string): number => Number.parseFloat(v) || 0;

/** The room its children take in a flex row or column; a spacer counts with its least size. */
function taken(el: HTMLElement, tall: boolean): number {
  const s = getComputedStyle(el);
  const kids = [...el.children] as HTMLElement[];
  const own = tall ? px(s.paddingTop) + px(s.paddingBottom) : px(s.paddingLeft) + px(s.paddingRight);
  const gaps = Math.max(0, kids.length - 1) * px(tall ? s.rowGap : s.columnGap);
  return kids.reduce((sum, k) => {
    if (k.classList.contains("ep-spacer")) return sum + px(tall ? getComputedStyle(k).minHeight : getComputedStyle(k).minWidth);
    return sum + (tall ? Math.max(k.scrollHeight, k.offsetHeight) : Math.max(k.scrollWidth, k.offsetWidth));
  }, own + gaps);
}

/**
 * How many groups are folded: 0 is none, `steps()` all. Measured again when the element changes its
 * size, and from anew when `content` does. Give `ref` to the element; its groups read `step`.
 */
export function foldToFit(axis: "width" | "height", steps: Accessor<number>, content: Accessor<unknown>): { ref: (el: HTMLElement) => void; step: Accessor<number> } {
  const [step, setStep] = createSignal(0);
  let el: HTMLElement | undefined;
  // What each step took, so that a window being resized does not build every step again and again.
  let known: number[] = [];
  const fit = (): void => {
    const room = axis === "height" ? el?.clientHeight : el?.clientWidth;
    if (!el || !room) return;
    const box = el;
    setStep(
      firstFit(steps(), room, (n) => {
        if (known[n] === undefined) {
          setStep(n);
          known[n] = taken(box, axis === "height");
        }
        return known[n];
      }),
    );
  };
  let frame = 0;
  createEffect(
    on([steps, content], () => {
      // After this frame's other changes (a text size is set on the page itself).
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        known = [];
        fit();
      });
    }),
  );
  onCleanup(() => cancelAnimationFrame(frame));
  return {
    step,
    ref: (e) => {
      el = e;
      const seen = new ResizeObserver(fit);
      seen.observe(e);
      onCleanup(() => seen.disconnect());
    },
  };
}
