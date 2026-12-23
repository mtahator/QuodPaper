// Zooming with the wheel and the touchpad (design language §17.5, §17.8). A pinch on a touchpad
// reaches the page as wheel events that say Ctrl though no key is down (deltaY = -100 ln of how far
// the fingers spread); Ctrl with the wheel says the same with the key down.

let ctrlDown = false;

/** How much one wheel event zooms: a pinch follows the fingers, a wheel goes by calm steps. */
export function zoomStep(e: { deltaY: number; deltaMode: number }, keyDown = ctrlDown): number {
  if (e.deltaMode === 1) return Math.exp(-e.deltaY * 0.05);
  // A step as large as a wheel's notch is a wheel, also when its key went down in another window.
  const pinch = !keyDown && Math.abs(e.deltaY) < 50;
  return Math.exp(-e.deltaY * (pinch ? 0.01 : 0.0025));
}

/** Ctrl with +, - or 0: the browser's own zoom of the interface. */
export function zoomsInterface(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): boolean {
  return (e.ctrlKey || e.metaKey) && !e.altKey && ["+", "=", "-", "_", "0"].includes(e.key);
}

/** The window lets pinches through (`zoom_hotkeys_enabled` in the host's `main.rs`: without it Windows
 *  keeps a touchpad's pinch from the page), and with them the browser's own zoom. That one is
 *  refused here: only the paper and the maps zoom, never the interface. */
export function keepInterfaceSize(): void {
  const key = (e: KeyboardEvent): void => {
    if (e.key === "Control") ctrlDown = e.type === "keydown";
  };
  window.addEventListener("keydown", key, true);
  window.addEventListener("keyup", key, true);
  window.addEventListener("blur", () => (ctrlDown = false));
  window.addEventListener("wheel", (e) => e.ctrlKey && e.preventDefault(), { passive: false });
  window.addEventListener("keydown", (e) => zoomsInterface(e) && e.preventDefault());
}
