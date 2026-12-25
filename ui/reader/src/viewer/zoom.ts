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

/** How long after a new size the pages are drawn sharp (ms). A pinch, the wheel, a window or a panel being pulled
 *  give many sizes in a row, and only the last is drawn; a press is one size, drawn at once, unless
 *  another came just before it (a key held down). */
export const SETTLE_MS = 180;
export const waitToDraw = (pressed: boolean, sinceLast: number): number => (pressed && sinceLast >= SETTLE_MS ? 0 : SETTLE_MS);

/** Ctrl with +, - or 0: the browser's own zoom of the interface. */
export function zoomsInterface(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): boolean {
  return (e.ctrlKey || e.metaKey) && !e.altKey && ["+", "=", "-", "_", "0"].includes(e.key);
}

/** A pinch as a Mac's web view reports it (`gesturechange`: how far the fingers spread since the start)
 *  as the wheel event other systems send, so that the paper and the maps know one kind. */
export function pinchWheel(scale: number, before: number): { deltaY: number; deltaMode: number; ctrlKey: boolean } {
  return { deltaY: -100 * Math.log(scale / before), deltaMode: 0, ctrlKey: true };
}

function wheelsOfPinches(): void {
  type Gesture = Event & { scale: number; clientX: number; clientY: number };
  let last = 1;
  const on = (type: string, f: (e: Gesture) => void): void =>
    window.addEventListener(type, (e) => (e.preventDefault(), f(e as Gesture)), { passive: false });
  on("gesturestart", () => (last = 1));
  on("gestureend", () => undefined);
  on("gesturechange", (e) => {
    if (!(e.scale > 0)) return;
    const wheel = new WheelEvent("wheel", { ...pinchWheel(e.scale, last), clientX: e.clientX, clientY: e.clientY, bubbles: true, cancelable: true });
    last = e.scale;
    e.target?.dispatchEvent(wheel);
  });
}

/** The window lets pinches through (`zoom_hotkeys_enabled` in the host's `system/windows.rs`: without it Windows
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
  wheelsOfPinches();
}
