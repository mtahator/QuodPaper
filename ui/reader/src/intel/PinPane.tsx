// The pin window (plan 2026-12-12 C4, changed 2026-12-14): cards pinned from any paper float over
// the page like a sticky note — stacked, each folds and closes with ×. It is moved by its head,
// resized from any edge or corner, and kept clear of the page's scroll bars; a double click on the
// head docks it at the right again. It unfolds from its button in the top bar and folds back into
// it. A click on a pinned picture or text goes to where it was pinned (its paper opened when
// closed). Pictures are drawn again at the window's width and zoom, so they stay sharp.

import type { RegionHit } from "@electropaper/bindings";
import { Icon, IconButton, type IconName, t } from "@electropaper/kit";
import { For, type JSX, Show, createEffect, createMemo, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { bus, renderUrl } from "../host";
import { openPlace } from "../shell/frame";
import { type Area, type Box, type Edge, type Pin, dragged, drawWidth, pinBox, pins, pinsHidden, placed, setPinBox, setPinsHidden, togglePin, unpin } from "./pins";

const EDGES: Edge[] = ["n", "s", "e", "w", "ne", "nw", "se", "sw"];
const still = (): boolean => globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

/** Fold the open window into its button (set while one is shown). */
let foldOpen: (() => void) | null = null;

/** The top bar button: unfolds the window, or folds it back. */
export function togglePins(): void {
  if (pinsHidden()) setPinsHidden(false);
  else if (foldOpen) foldOpen();
  else setPinsHidden(true);
}

/** Grow from (or shrink into) the top bar button. */
function fromButton(el: HTMLElement, back: boolean): Promise<void> {
  const button = document.querySelector<HTMLElement>("[data-pins-button]");
  if (!button || still() || !el.animate) return Promise.resolve();
  const b = button.getBoundingClientRect();
  const r = el.getBoundingClientRect();
  el.style.transformOrigin = `${b.left + b.width / 2 - r.left}px ${b.top + b.height / 2 - r.top}px`;
  const frames = [
    { transform: "scale(0.08)", opacity: 0 },
    { transform: "none", opacity: 1 },
  ];
  return el
    .animate(back ? frames.reverse() : frames, { duration: back ? 150 : 190, easing: back ? "ease-in" : "cubic-bezier(0.2, 0.8, 0.2, 1)" })
    .finished.then(() => undefined)
    .catch(() => undefined);
}

export function PinPane(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  return (
    <Show when={pins().length > 0 && !pinsHidden()}>
      <PinList paper={props.paper} goTo={props.goTo} />
    </Show>
  );
}

function PinList(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  let box: HTMLElement | undefined;
  const [area, setArea] = createSignal<Area>({ w: 800, h: 600 });
  // While dragging, the window follows the pointer; it is kept when the pointer is let go.
  const [live, setLive] = createSignal<Box | null>(null);
  const [zoom, setZoom] = createSignal(1);
  const rect = createMemo(() => live() ?? placed(pinBox(), area()));
  onMount(() => {
    // The page's area without its scroll bars: the window never covers them.
    const scroller = box?.parentElement?.querySelector<HTMLElement>(".scroller");
    if (!scroller) return;
    const measure = (): void => {
      setArea({ w: scroller.clientWidth, h: scroller.clientHeight });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(scroller);
    onCleanup(() => ro.disconnect());
    if (box) void fromButton(box, false);
    foldOpen = () => {
      if (box) void fromButton(box, true).then(() => setPinsHidden(true));
      else setPinsHidden(true);
    };
    onCleanup(() => {
      foldOpen = null;
    });
  });
  const inner = (): number => Math.max(120, rect().w - 26);
  /** Where it was pinned: in this paper the page scrolls there; another paper comes forward. */
  const go = (p: Pin): void => (p.paper === props.paper ? props.goTo(p.page, p.y) : openPlace(p.paper, p.page, p.y));

  /** Move by the head or resize from an edge, following the pointer until it is let go. */
  const drag = (edge: Edge) => (e: PointerEvent) => {
    if (e.button !== 0) return;
    if (edge === "move" && (e.target as HTMLElement).closest("button")) return;
    e.preventDefault();
    const from = rect();
    const x0 = e.clientX;
    const y0 = e.clientY;
    const el = e.currentTarget as HTMLElement;
    try {
      el.setPointerCapture(e.pointerId);
    } catch {
      // A pointer the system does not know (a pen lifted already): the drag still follows it.
    }
    const move = (m: PointerEvent): void => {
      setLive(dragged(from, edge, m.clientX - x0, m.clientY - y0, area()));
    };
    const up = (): void => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      const done = live();
      setLive(null);
      if (done) setPinBox(done);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };

  return (
    <aside
      class="pin-pane"
      classList={{ dragging: !!live() }}
      ref={box}
      aria-label={t("pin.pane")}
      style={{ left: `${rect().x}px`, top: `${rect().y}px`, width: `${rect().w}px`, height: `${rect().h}px` }}
    >
      <div class="pin-head" onPointerDown={drag("move")} onDblClick={() => setPinBox(null)} data-tip={t("pin.move_tip")}>
        <Icon name="grip-vertical" size={14} />
        <Icon name="pin" size={14} />
        <strong>{t("pin.pane")}</strong>
        <span class="muted small">{pins().length}</span>
        <span class="ep-spacer" />
        <IconButton icon="zoom-out" size="sm" label={t("viewer.zoom_out")} disabled={zoom() <= 1} onClick={() => setZoom((z) => Math.max(1, z / 1.5))} />
        <IconButton icon="zoom-in" size="sm" label={t("viewer.zoom_in")} disabled={zoom() >= 4} onClick={() => setZoom((z) => Math.min(4, z * 1.5))} />
        <IconButton icon="minus" size="sm" label={t("pin.minimize")} onClick={() => foldOpen?.()} />
      </div>
      <div class="pin-cards">
        <For each={pins()}>
          {(p) => (
            <section class="pin-card" classList={{ folded: !!p.collapsed, elsewhere: p.paper !== props.paper }}>
              <div class="pin-card-head">
                <button type="button" class="pin-fold" aria-expanded={!p.collapsed} onClick={() => togglePin(p.id)}>
                  <Icon name={p.collapsed ? "chevron-down" : "chevron-up"} size={14} />
                  <Icon name={p.icon as IconName} size={14} />
                  <span class="pin-title">{p.title}</span>
                </button>
                <IconButton icon="arrow-right" size="sm" label={t("pin.go_to", { page: p.page })} onClick={() => go(p)} />
                <IconButton icon="x" size="sm" label={t("pin.unpin")} onClick={() => unpin(p.id)} />
              </div>
              <Show when={p.paper !== props.paper}>
                <p class="pin-from small">{t("pin.from", { paper: p.paperTitle ?? t("pin.other_paper") })}</p>
              </Show>
              <Show when={!p.collapsed}>
                {/* The whole body goes to the place; the arrow above does the same from the keyboard. */}
                <div class="pin-body pin-go" data-tip={t("pin.go_tip")} onClick={() => go(p)}>
                  <Show when={p.file && p.rect}>
                    <PinPicture pin={p} width={inner() * zoom()} draw={drawWidth(inner(), zoom(), globalThis.devicePixelRatio || 1)} />
                  </Show>
                  <Show when={p.text}>
                    <p class="pin-text">{p.text}</p>
                  </Show>
                </div>
              </Show>
            </section>
          )}
        </For>
      </div>
      <For each={EDGES}>{(edge) => <div class="pin-grip" data-edge={edge} aria-hidden="true" onPointerDown={drag(edge)} />}</For>
    </aside>
  );
}

function PinPicture(props: { pin: Pin; width: number; draw: number }): JSX.Element {
  const [hit] = createResource(
    () => props.draw,
    (w) => {
      const r = props.pin.rect;
      if (!props.pin.file || !r) return Promise.resolve(null);
      return bus("document.region", { file: props.pin.file, page: r.page, rect: r, width_px: w }).catch(() => null) as Promise<RegionHit | null>;
    },
  );
  // The picture drawn before stays until the sharper one is ready.
  const [shown, setShown] = createSignal<string | null>(null);
  createEffect(() => {
    const h = hit();
    if (h) setShown(renderUrl(h.image.hash));
  });
  return (
    <div class="pin-picture">
      <Show when={shown()}>{(u) => <img src={u()} alt={props.pin.title} style={{ width: `${props.width}px` }} />}</Show>
    </div>
  );
}
