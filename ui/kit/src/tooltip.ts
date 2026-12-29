// Tooltips (guideline §6, §8): any element with `data-tip` shows it after a short delay on hover
// or keyboard focus. One tooltip element per window; installed once at start-up.

import { place } from "./place";

const DELAY_MS = 500;

export function installTooltips(): void {
  const tip = document.createElement("div");
  tip.className = "ep-tooltip";
  tip.setAttribute("role", "tooltip");
  tip.hidden = true;
  document.body.append(tip);
  let timer: number | undefined;
  let current: HTMLElement | null = null;
  /** The tip belongs to what the keys reached; a mouse that rests does not take it away. */
  let byKeys = false;

  const hide = (): void => {
    window.clearTimeout(timer);
    tip.hidden = true;
    current = null;
    byKeys = false;
  };
  const show = (el: HTMLElement): void => {
    const text = el.dataset.tip;
    if (!text || !el.isConnected) return;
    tip.textContent = text;
    tip.hidden = false;
    const r = el.getBoundingClientRect();
    const w = tip.offsetWidth;
    const h = tip.offsetHeight;
    // Below by default; to the right for vertical rails; above near the bottom edge.
    const rail = !!el.closest("[data-tip-side='right']");
    const p = place(r, { w, h }, { w: window.innerWidth, h: window.innerHeight, top: 4, bottom: 4 }, rail ? { prefer: ["right"], align: "center", margin: 4 } : { prefer: ["below", "above"], gap: 6, margin: 4 });
    tip.style.left = `${p.left}px`;
    tip.style.top = `${p.top}px`;
  };
  const arm = (e: Event): void => {
    // A page that scrolls under a resting mouse sends this too.
    if (byKeys && e.type === "pointerover") return;
    const el = (e.target as HTMLElement | null)?.closest?.<HTMLElement>("[data-tip]") ?? null;
    if (el === current) return;
    hide();
    if (!el) return;
    current = el;
    byKeys = e.type === "focusin" && el.matches(":focus-visible");
    timer = window.setTimeout(() => show(el), DELAY_MS);
  };
  document.addEventListener("pointerover", arm);
  document.addEventListener("focusin", arm);
  document.addEventListener("pointermove", (e) => {
    if (!byKeys || (e.movementX === 0 && e.movementY === 0)) return;
    byKeys = false;
    arm(e);
  });
  document.addEventListener("pointerdown", hide, true);
  document.addEventListener("keydown", hide, true);
  // What the keys reach may be scrolled into view first: its tip still comes.
  const scrolled = (): void => {
    if (!tip.hidden || current !== document.activeElement) hide();
  };
  document.addEventListener("scroll", scrolled, true);
  document.addEventListener("focusout", hide);
}
