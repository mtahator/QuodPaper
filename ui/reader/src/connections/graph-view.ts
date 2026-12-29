// The canvas shell of the two graph views (the library map and the connected-papers view): its
// size, when it is drawn, the flat and the turning 3D view, pointer, wheel and keys, and names.
// Each view says where its things are, what is under the pointer, and draws them.

import { theme } from "@quodpaper/kit";
import { type Accessor, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";

import { drawLoop } from "./loop";
import { zoomStep } from "../viewer/zoom";
import { type Camera, DEFAULT_CAMERA, clamp, project } from "./scene";
import { FITTED, type Pt, type View, fitTo, toScreen, zoomAt } from "./view2d";

export type Mode = "flat" | "depth";

/** Where something is drawn, with its depth and size factor. */
export interface Place {
  x: number;
  y: number;
  z: number;
  scale: number;
}

/** A thing in space as the engine gives it. */
export interface Spot {
  at: number[];
  flat?: number[];
}

export interface GraphViewOptions<P> {
  mode: Accessor<Mode>;
  /** The things shown, or none yet (nothing turns then). */
  spots: () => readonly Spot[] | null;
  /** Room left round the flat view. */
  pad: number;
  initial: { w: number; h: number };
  under: (x: number, y: number) => P | null;
  draw: (ctx: CanvasRenderingContext2D, frame: { w: number; h: number; dpr: number }) => void;
  /** Read every signal the drawing depends on, beyond the view's own. */
  watch: () => void;
  /** The thing Enter picks, by its place in `spots`. */
  pickAt: (index: number) => P;
  /** Something, or nothing, was picked with the pointer or Enter; without it, it is just picked. */
  onPick?: (p: P | null, at?: Pt) => void;
  /** Esc on the canvas. */
  onEscape?: () => void;
  /** The pointer moved over nothing being dragged, or left. */
  onPoint?: (at: Pt, over: P | null) => void;
  onLeave?: () => void;
}

/** A paper's place on the flat map: the engine's plane, else its 3D place seen from the front. */
export function flatOf(p: Spot): Pt {
  const [x, y] = p.flat ?? [];
  return x !== undefined && y !== undefined ? { x, y } : { x: p.at[0] ?? 0, y: p.at[1] ?? 0 };
}

/** Whether a colour (as CSS gives it) is dark. */
export function isDark(css: string): boolean {
  const m = /^#([0-9a-f]{6})$/i.exec(css) ?? null;
  if (m) {
    const n = Number.parseInt(m[1] ?? "ffffff", 16);
    return ((n >> 16) & 255) * 0.299 + ((n >> 8) & 255) * 0.587 + (n & 255) * 0.114 < 128;
  }
  const rgb = /rgba?\(\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)/.exec(css);
  if (rgb) return Number(rgb[1]) * 0.299 + Number(rgb[2]) * 0.587 + Number(rgb[3]) * 0.114 < 128;
  return false;
}

/** The legend's box in the canvas's pixels, kept free of names. */
export function legendRect(el: HTMLElement, canvas: HTMLCanvasElement): { x: number; y: number; w: number; h: number } {
  const a = el.getBoundingClientRect();
  const b = canvas.getBoundingClientRect();
  return { x: a.left - b.left, y: a.top - b.top, w: a.width, h: a.height };
}

/** A name with a ring of the background round it, so that it is read over lines. */
export function halo(ctx: CanvasRenderingContext2D, bg: string, text: string, x: number, y: number): void {
  ctx.strokeStyle = bg;
  ctx.lineWidth = 3.5;
  ctx.lineJoin = "round";
  ctx.strokeText(text, x, y);
  ctx.fillText(text, x, y);
}

export function createGraphView<P>(o: GraphViewOptions<P>) {
  let canvas: HTMLCanvasElement | undefined;
  let size = o.initial;
  /** Where the things were last drawn. */
  let shown: Pt[] = [];
  const [view, setView] = createSignal<View>(FITTED);
  const [camera, setCamera] = createSignal<Camera>(DEFAULT_CAMERA);
  const [spinning, setSpinning] = createSignal(o.mode() === "depth");
  const [hover, setHover] = createSignal<P | null>(null);
  const [picked, setPicked] = createSignal<P | null>(null);
  const [focusIndex, setFocusIndex] = createSignal(0);
  const [sized, setSized] = createSignal(0);
  let drag: { x: number; y: number; moved: boolean } | null = null;

  const frame = (): boolean => {
    const turning = o.mode() === "depth" && spinning() && !!o.spots();
    if (turning) setCamera((c) => ({ ...c, yaw: c.yaw + 0.0025 }));
    const ctx = canvas?.getContext("2d");
    if (canvas && ctx) {
      const dpr = window.devicePixelRatio || 1;
      const { w, h } = size;
      if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
      if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, w, h);
      o.draw(ctx, { w, h, dpr });
    }
    return turning;
  };
  const loop = drawLoop(frame, (f) => requestAnimationFrame(f), (id) => cancelAnimationFrame(id));

  onMount(() => {
    const ro = new ResizeObserver(() => {
      if (!canvas) return;
      const r = canvas.getBoundingClientRect();
      size = { w: Math.max(200, r.width), h: Math.max(200, r.height) };
      setSized((n) => n + 1);
    });
    if (canvas) ro.observe(canvas);
    onCleanup(() => {
      ro.disconnect();
      loop.stop();
    });
  });
  createEffect(() => {
    // The colours are read from the page when it is drawn, so another theme is another drawing.
    theme();
    o.watch();
    o.mode();
    view();
    camera();
    spinning();
    hover();
    picked();
    focusIndex();
    sized();
    loop.invalidate();
  });
  createEffect(on(o.mode, (m) => setSpinning(m === "depth"), { defer: true }));

  /** Where each spot is drawn now. */
  const places = (spots: readonly Spot[]): Place[] => {
    const { w, h } = size;
    let out: Place[];
    if (o.mode() === "flat") {
      const flat = spots.map(flatOf);
      const f = fitTo(flat, w, h, o.pad);
      out = flat.map((q) => ({ ...toScreen(q, f, view(), w, h), z: 0, scale: 1 }));
    } else out = spots.map((p) => project([p.at[0] ?? 0, p.at[1] ?? 0, p.at[2] ?? 0], camera(), w, h));
    shown = out;
    return out;
  };

  const choose = (p: P | null, at?: Pt): void => {
    if (o.onPick) o.onPick(p, at);
    else setPicked(() => p);
  };
  const local = (e: MouseEvent): Pt => {
    const r = canvas?.getBoundingClientRect();
    return { x: e.clientX - (r?.left ?? 0), y: e.clientY - (r?.top ?? 0) };
  };
  const cursor = (c: string): void => {
    if (canvas) canvas.style.cursor = c;
  };
  const zoomBy = (factor: number, at?: Pt): void => {
    if (o.mode() === "flat") setView((v) => zoomAt(v, factor, at?.x ?? size.w / 2, at?.y ?? size.h / 2, size.w, size.h));
    else setCamera((c) => clamp({ ...c, zoom: c.zoom * factor }));
  };
  const fitView = (): void => {
    setView(FITTED);
    setCamera(DEFAULT_CAMERA);
  };
  /** In reading order on the screen: top to bottom, left to right. */
  const screenOrder = (): number[] =>
    shown
      .map((p, i) => ({ p, i }))
      .sort((a, b) => Math.round(a.p.y / 40) - Math.round(b.p.y / 40) || a.p.x - b.p.x)
      .map((x) => x.i);

  /** Drag moves (flat) or turns (3D), the wheel zooms at the pointer, a click chooses, the
   *  arrows walk and Enter picks; for the canvas element. */
  const events = {
    onPointerDown: (e: PointerEvent): void => {
      setSpinning(false);
      setHover(null);
      drag = { ...local(e), moved: false };
      canvas?.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: PointerEvent): void => {
      const p = local(e);
      if (drag) {
        const dx = p.x - drag.x;
        const dy = p.y - drag.y;
        if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
        if (drag.moved) {
          if (o.mode() === "flat") setView((v) => ({ ...v, x: v.x + dx, y: v.y + dy }));
          else setCamera((c) => clamp({ ...c, yaw: c.yaw + dx * 0.008, pitch: c.pitch + dy * 0.008 }));
          drag = { ...p, moved: true };
        }
        cursor("grabbing");
        return;
      }
      const u = o.under(p.x, p.y);
      if (JSON.stringify(u) !== JSON.stringify(hover())) setHover(() => u);
      o.onPoint?.(p, u);
      cursor(u ? "pointer" : "grab");
    },
    onPointerUp: (e: PointerEvent): void => {
      const was = drag;
      drag = null;
      cursor("grab");
      if (was && !was.moved) {
        const p = local(e);
        choose(o.under(p.x, p.y), p);
      }
    },
    onPointerCancel: (): void => {
      drag = null;
      cursor("grab");
    },
    onPointerLeave: (): void => {
      setHover(null);
      o.onLeave?.();
    },
    onWheel: (e: WheelEvent): void => {
      e.preventDefault();
      setSpinning(false);
      zoomBy(e.ctrlKey ? zoomStep(e) : Math.exp(-e.deltaY * 0.0015), local(e));
    },
    onDblClick: (e: MouseEvent): void => zoomBy(1.6, local(e)),
    onKeyDown: (e: KeyboardEvent): void => {
      const n = o.spots()?.length ?? 0;
      if (!n) return;
      const order = screenOrder();
      const at = order.indexOf(focusIndex());
      if (e.key === "ArrowRight" || e.key === "ArrowDown") setFocusIndex(order[(at + 1) % n] ?? 0);
      else if (e.key === "ArrowLeft" || e.key === "ArrowUp") setFocusIndex(order[(at - 1 + n) % n] ?? 0);
      else if (e.key === "Enter") choose(o.pickAt(focusIndex()));
      else if (e.key === "Escape" && o.onEscape) o.onEscape();
      else if (e.key === "+" || e.key === "=") zoomBy(1.25);
      else if (e.key === "-") zoomBy(0.8);
      else if (e.key === "0") fitView();
      else return;
      e.preventDefault();
      setSpinning(false);
    },
  };

  return {
    ref: (el: HTMLCanvasElement): void => void (canvas = el),
    events,
    view,
    setView,
    camera,
    setSpinning,
    hover,
    setHover,
    picked,
    setPicked,
    focusIndex,
    places,
    zoomBy,
    fitView,
    dragging: (): boolean => drag !== null,
    /** The canvas has the keyboard: its walked-to thing is shown. */
    focused: (): boolean => document.activeElement === canvas,
    canvas: (): HTMLCanvasElement => canvas as HTMLCanvasElement,
  };
}
