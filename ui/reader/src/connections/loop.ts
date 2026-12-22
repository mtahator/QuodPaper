// Drawing on demand: a frame is asked for only when something changed, or while the drawing
// moves by itself. An idle view costs nothing.

export interface Loop {
  /** Something changed: draw at the next frame. */
  invalidate: () => void;
  stop: () => void;
}

/** `frame` draws and answers whether another frame is wanted by itself (a slow turn). */
export function drawLoop(frame: () => boolean, ask: (f: () => void) => number, forget: (id: number) => void): Loop {
  let waiting = 0;
  let stopped = false;
  const tick = (): void => {
    // Kept until the drawing is done: what changes during it is in this very frame.
    const again = frame();
    waiting = 0;
    if (again) invalidate();
  };
  const invalidate = (): void => {
    if (!waiting && !stopped) waiting = ask(tick);
  };
  return {
    invalidate,
    stop() {
      stopped = true;
      if (waiting) forget(waiting);
      waiting = 0;
    },
  };
}
