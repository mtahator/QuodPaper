// The connections map (design connections-2026-12-16 §16.9): every paper of the library that
// has a connection, drawn as a dot; lines by kind, thicker when stronger. A click on a paper
// opens it; the open paper is marked.

import { Button, Dialog, t } from "@electropaper/kit";
import { For, type JSX, Show, createResource, createSignal } from "solid-js";

import { openPaper } from "../references/state";
import { layout } from "./layout";
import { type Edge, graph, kindLabel, strength, titleOf } from "./state";

const W = 760;
const H = 480;

export function ConnectionsMap(props: { focus: string | null; onClose: () => void }): JSX.Element {
  const [drawn] = createResource(async () => {
    const g = await graph();
    const ids = [...new Set(g.edges.flatMap((e) => [e.a, e.b]))];
    const titles = new Map<string, string>(await Promise.all(ids.map(async (id) => [id, await titleOf(id)] as [string, string])));
    const at = new Map(layout(ids, g.edges.map((e) => ({ a: e.a, b: e.b, weight: e.confidence })), W, H).map((p) => [p.id, p]));
    return { edges: g.edges, at, titles };
  });
  const [hover, setHover] = createSignal<Edge | null>(null);
  return (
    <Dialog size="lg" title={t("connections.map_title")} onCancel={props.onClose} actions={<Button onClick={props.onClose}>{t("common.close")}</Button>}>
      <Show when={drawn()} fallback={<p class="muted">{t("viewer.loading")}</p>}>
        {(d) => (
          <Show when={d().edges.length} fallback={<p class="muted">{t("connections.map_empty")}</p>}>
            <svg class="connections-map" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t("connections.map_title")}>
              <For each={d().edges}>
                {(e) => {
                  const a = d().at.get(e.a);
                  const b = d().at.get(e.b);
                  return (
                    <line
                      class={`map-edge map-${e.kind}`}
                      x1={a?.x}
                      y1={a?.y}
                      x2={b?.x}
                      y2={b?.y}
                      stroke-width={1 + 3 * e.confidence}
                      onMouseEnter={() => setHover(e)}
                      onMouseLeave={() => setHover(null)}
                    >
                      <title>{`${kindLabel(e.kind)} · ${strength(e.confidence)}`}</title>
                    </line>
                  );
                }}
              </For>
              <For each={[...d().at.values()]}>
                {(p) => (
                  <g class="map-paper" classList={{ focus: p.id === props.focus }} transform={`translate(${p.x} ${p.y})`} onClick={() => openPaper(p.id)}>
                    <circle r={p.id === props.focus ? 8 : 6} />
                    <text y={-10}>{(d().titles.get(p.id) ?? "").slice(0, 32)}</text>
                    <title>{d().titles.get(p.id) ?? ""}</title>
                  </g>
                )}
              </For>
            </svg>
            <p class="muted small map-hover">{hover() ? `${kindLabel(hover()?.kind ?? "related")} · ${strength(hover()?.confidence ?? 0)}` : " "}</p>
          </Show>
        )}
      </Show>
    </Dialog>
  );
}
