/** Follow a pointer that is down until it is let go or taken away (`pointercancel`: a touch that
 *  became a scroll, a lost pen), on the window so that it goes on outside the thing dragged.
 *  Returns a function that stops following. */
export function followPointer(on: { move?: (e: PointerEvent) => void; end: (e: PointerEvent, cancelled: boolean) => void }, target: EventTarget = window): () => void {
  const move = (e: Event): void => on.move?.(e as PointerEvent);
  const end = (e: Event): void => {
    stop();
    on.end(e as PointerEvent, e.type === "pointercancel");
  };
  const stop = (): void => {
    target.removeEventListener("pointermove", move);
    target.removeEventListener("pointerup", end);
    target.removeEventListener("pointercancel", end);
  };
  target.addEventListener("pointermove", move);
  target.addEventListener("pointerup", end);
  target.addEventListener("pointercancel", end);
  return stop;
}
