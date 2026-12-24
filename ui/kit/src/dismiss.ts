// How a floating thing goes away (design language §17.7): Esc, a click elsewhere, and for a hover
// pop-up a scroll; Esc gives the focus back to where it was.

export interface DismissOptions {
  close: () => void;
  /** Whether an element belongs to it (itself, what opened it): a click there keeps it. Without
   *  this, a click elsewhere does not close it. */
  inside?: (el: Element) => boolean;
  /** Not for it now: something over it is open. */
  blocked?: (e: Event) => boolean;
  /** What Esc does besides closing: keeps the key from the page below (`stop`), also marks it
   *  used (`take`), or lets it go on (`pass`). */
  escape?: "stop" | "take" | "pass";
  /** Whether this scroll or wheel closes it. */
  scrolled?: (e: Event) => boolean;
}

/** Watch for what closes it, from now (the moment it opened) until the returned function. */
export function dismissable(o: DismissOptions): () => void {
  const before = document.activeElement as HTMLElement | null;
  const key = (e: KeyboardEvent): void => {
    if (e.key !== "Escape" || o.blocked?.(e)) return;
    const escape = o.escape ?? "stop";
    if (escape !== "pass") e.stopPropagation();
    if (escape === "take") e.preventDefault();
    const now = document.activeElement;
    const ours = !now || now === document.body || !!o.inside?.(now);
    o.close();
    if (ours && before?.isConnected && before !== document.body) before.focus({ preventScroll: true });
  };
  const down = (e: PointerEvent): void => {
    if (o.inside && e.target instanceof Element && !o.inside(e.target) && !o.blocked?.(e)) o.close();
  };
  const moved = (e: Event): void => {
    if (o.scrolled?.(e)) o.close();
  };
  window.addEventListener("keydown", key, true);
  window.addEventListener("pointerdown", down, true);
  if (o.scrolled) {
    window.addEventListener("scroll", moved, true);
    window.addEventListener("wheel", moved, { capture: true, passive: true });
  }
  return () => {
    window.removeEventListener("keydown", key, true);
    window.removeEventListener("pointerdown", down, true);
    window.removeEventListener("scroll", moved, true);
    window.removeEventListener("wheel", moved, true);
  };
}
