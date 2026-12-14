// The pin pane (plan 2026-12-12 C4, changed 2026-12-14): cards pinned from any paper stay at the
// side of the page while any paper is read — stacked, each folds and closes with ×. A click on a
// pinned picture or text goes to where it was pinned (its paper opened when closed). The pane is
// glass over the page and slides into the side like a drawer, leaving a tab. Pictures are drawn
// again at the pane's width and zoom, so a figure stays sharp when the pane is zoomed.

import type { RegionHit } from "@electropaper/bindings";
import { Icon, IconButton, type IconName, t } from "@electropaper/kit";
import { For, type JSX, Show, createEffect, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { bus, renderUrl } from "../host";
import { openPlace } from "../shell/frame";
import { type Pin, drawWidth, pins, pinsHidden, setPinsHidden, togglePin, unpin } from "./pins";

export function PinPane(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  return (
    <Show when={pins().length > 0}>
      <Show
        when={!pinsHidden()}
        fallback={
          <button type="button" class="pin-drawer-tab" aria-label={t("pin.show", { n: pins().length })} data-tip={t("pin.show", { n: pins().length })} onClick={() => setPinsHidden(false)}>
            <Icon name="chevron-left" size={14} />
            <Icon name="pin" size={14} />
            <span>{pins().length}</span>
          </button>
        }
      >
        <PinList paper={props.paper} goTo={props.goTo} />
      </Show>
    </Show>
  );
}

function PinList(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  let box: HTMLElement | undefined;
  const [width, setWidth] = createSignal(300);
  const [zoom, setZoom] = createSignal(1);
  onMount(() => {
    if (!box) return;
    const ro = new ResizeObserver(() => box && setWidth(box.clientWidth));
    ro.observe(box);
    onCleanup(() => ro.disconnect());
  });
  const inner = (): number => Math.max(120, width() - 26);
  /** Where it was pinned: in this paper the page scrolls there; another paper comes forward. */
  const go = (p: Pin): void => (p.paper === props.paper ? props.goTo(p.page, p.y) : openPlace(p.paper, p.page, p.y));
  return (
    <aside class="pin-pane" ref={box} aria-label={t("pin.pane")}>
      <div class="pin-head">
        <Icon name="pin" size={14} />
        <strong>{t("pin.pane")}</strong>
        <span class="muted small">{pins().length}</span>
        <span class="ep-spacer" />
        <IconButton icon="zoom-out" size="sm" label={t("viewer.zoom_out")} disabled={zoom() <= 1} onClick={() => setZoom((z) => Math.max(1, z / 1.5))} />
        <IconButton icon="zoom-in" size="sm" label={t("viewer.zoom_in")} disabled={zoom() >= 4} onClick={() => setZoom((z) => Math.min(4, z * 1.5))} />
        <IconButton icon="chevron-right" size="sm" label={t("pin.minimize")} onClick={() => setPinsHidden(true)} />
      </div>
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
