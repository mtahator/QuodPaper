// The pin pane (plan 2026-12-12 C4): cards pinned from the page stay at its side while the paper is
// read — stacked, each folds and closes with ×, and goes to its place. Pictures are drawn again at
// the pane's width and zoom, so a figure stays sharp when the pane is zoomed.

import type { RegionHit } from "@electropaper/bindings";
import { Icon, IconButton, type IconName, t } from "@electropaper/kit";
import { For, type JSX, Show, createEffect, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { bus, renderUrl } from "../host";
import { type Pin, drawWidth, pinsOf, togglePin, unpin } from "./pins";

export function PinPane(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  return (
    <Show when={pinsOf(props.paper).length > 0}>
      <PinList paper={props.paper} goTo={props.goTo} />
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
  return (
    <aside class="pin-pane" ref={box} aria-label={t("pin.pane")}>
      <div class="pin-head">
        <Icon name="pin" size={14} />
        <strong>{t("pin.pane")}</strong>
        <span class="ep-spacer" />
        <IconButton icon="zoom-out" size="sm" label={t("viewer.zoom_out")} disabled={zoom() <= 1} onClick={() => setZoom((z) => Math.max(1, z / 1.5))} />
        <IconButton icon="zoom-in" size="sm" label={t("viewer.zoom_in")} disabled={zoom() >= 4} onClick={() => setZoom((z) => Math.min(4, z * 1.5))} />
      </div>
      <For each={pinsOf(props.paper)}>
        {(p) => (
          <section class="pin-card" classList={{ folded: !!p.collapsed }}>
            <div class="pin-card-head">
              <button type="button" class="pin-fold" aria-expanded={!p.collapsed} onClick={() => togglePin(props.paper, p.id)}>
                <Icon name={p.collapsed ? "chevron-down" : "chevron-up"} size={14} />
                <Icon name={p.icon as IconName} size={14} />
                <span class="pin-title">{p.title}</span>
              </button>
              <IconButton icon="arrow-right" size="sm" label={t("pin.go_to", { page: p.page })} onClick={() => props.goTo(p.page, p.y)} />
              <IconButton icon="x" size="sm" label={t("pin.unpin")} onClick={() => unpin(props.paper, p.id)} />
            </div>
            <Show when={!p.collapsed}>
              <div class="pin-body">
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
