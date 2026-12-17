// The library map (design connections-2026-12-16 §17): the papers of the folder shown, or of the
// papers selected, in 3D. Close in meaning is close in space; connections are coloured by kind;
// clouds are fields; diamonds are the methods and equations papers share. Hover names a thing; a
// click opens its box, and for a connection the box asks the model why the two connect.

import type { Edge, EdgeKind, LibraryMap, MapMark, Paper } from "@electropaper/bindings";
import { BusError } from "@electropaper/bindings";
import { Button, Icon, t } from "@electropaper/kit";
import { For, type JSX, Show, createEffect, createMemo, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { bus } from "../host";
import { type Camera, DEFAULT_CAMERA, type Hittable, backToFront, clamp, fade, pick, project, toSegment } from "./scene";
import { explain, kindLabel, strength } from "./state";

/** Edge colours by kind (design §17.3); the same in every theme. */
export const KIND_COLOUR: Record<EdgeKind, string> = {
  same_equation: "#4f8cf7",
  special_case: "#9b6cf0",
  same_method: "#35b36b",
  same_method_other_names: "#1fb3a6",
  method_applied_to_problem: "#e5a43a",
  same_problem: "#e0699b",
  cross_field_analogy: "#d66cf0",
  shared_data: "#8a8f98",
  shared_source: "#8a8f98",
  related: "#8a8f98",
};
/** Cloud hues, one per field in order. */
const FIELD_HUES = [212, 150, 32, 280, 350, 190, 60, 0];

type Picked = { kind: "paper"; index: number } | { kind: "edge"; index: number } | { kind: "mark"; index: number } | null;

export function MapView(props: { ids: string[]; scope: string; onOpen: (p: Paper) => void }): JSX.Element {
  const ids = (): string[] => props.ids;
  const [version, setVersion] = createSignal(0);
  const [map] = createResource(
    () => [ids(), version()] as const,
    ([papers]) => bus("connections.map", { papers }),
  );
  // Every paper of the library, for titles and opening (the map may outlive the list shown).
  const [library] = createResource(() =>
    bus("workspace.list_papers", { limit: 1000, offset: 0, query: null, collection: null, unfiled: false, tag: null, sort: "added" }),
  );
  const byId = createMemo(() => new Map((library() ?? []).map((p) => [p.id, p])));
  const title = (id: string): string => {
    const p = byId().get(id);
    return p?.title ?? p?.original_name ?? id.slice(0, 8);
  };
  const [reading, setReading] = createSignal(false);
  const readMissing = async (): Promise<void> => {
    setReading(true);
    try {
      await bus("connections.profile_library", { papers: map()?.not_profiled ?? [], force: false });
      setVersion((v) => v + 1);
    } finally {
      setReading(false);
    }
  };

  const [camera, setCamera] = createSignal<Camera>(DEFAULT_CAMERA);
  const [spinning, setSpinning] = createSignal(true);
  const [hidden, setHidden] = createSignal<ReadonlySet<EdgeKind>>(new Set());
  const [hover, setHover] = createSignal<Picked>(null);
  const [picked, setPicked] = createSignal<Picked>(null);
  const [focusIndex, setFocusIndex] = createSignal(0);
  const kinds = createMemo(() => [...new Set((map()?.edges ?? []).map((e) => e.kind))]);
  const degree = createMemo(() => {
    const m = map();
    const d = new Map<string, number>();
    for (const e of m?.edges ?? []) {
      d.set(e.a, (d.get(e.a) ?? 0) + 1);
      d.set(e.b, (d.get(e.b) ?? 0) + 1);
    }
    return d;
  });

  let canvas!: HTMLCanvasElement;
  let box!: HTMLDivElement;
  let size = { w: 800, h: 600 };
  let hits: Hittable[] = [];
  let segments: { index: number; a: { x: number; y: number }; b: { x: number; y: number } }[] = [];

  const colours = (): { fg: string; muted: string; bg: string; accent: string } => {
    const s = getComputedStyle(box);
    return { fg: s.getPropertyValue("--fg").trim() || "#222", muted: s.getPropertyValue("--fg-muted").trim() || "#777", bg: s.getPropertyValue("--bg-sunken").trim() || "#fff", accent: s.getPropertyValue("--accent").trim() || "#4f8cf7" };
  };

  const draw = (): void => {
    const m = map();
    const ctx = canvas?.getContext("2d");
    if (!m || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const { w, h } = size;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const cam = camera();
    const c = colours();
    const at = (p: readonly number[]) => project([p[0] ?? 0, p[1] ?? 0, p[2] ?? 0], cam, w, h);
    const r = Math.min(w, h) * 0.4;

    // Clouds, far first.
    const clouds = backToFront(m.fields.map((f, i) => ({ f, i, ...at(f.centre) })));
    for (const cl of clouds) {
      const hue = FIELD_HUES[cl.i % FIELD_HUES.length] ?? 212;
      const rad = Math.max(30, cl.f.radius * r * cl.scale * 1.1);
      const g = ctx.createRadialGradient(cl.x, cl.y, rad * 0.1, cl.x, cl.y, rad);
      g.addColorStop(0, `hsla(${hue}, 75%, 58%, 0.28)`);
      g.addColorStop(0.6, `hsla(${hue}, 75%, 58%, 0.12)`);
      g.addColorStop(1, `hsla(${hue}, 75%, 58%, 0)`);
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.arc(cl.x, cl.y, rad, 0, Math.PI * 2);
      ctx.fill();
    }

    const pts = m.papers.map((p) => at(p.at));
    const markPts = m.marks.map((k) => at(k.at));
    const sel = picked();
    const hov = hover();
    const near = (e: Edge, i: number): boolean => {
      const s = sel ?? hov;
      if (!s) return false;
      if (s.kind === "edge") return s.index === i;
      if (s.kind === "paper") return m.papers[s.index]?.paper === e.a || m.papers[s.index]?.paper === e.b;
      return false;
    };
    const index = new Map(m.papers.map((p, i) => [p.paper, i]));
    segments = [];

    // Mark links: thin dotted lines to their papers.
    ctx.setLineDash([2, 4]);
    m.marks.forEach((k, mi) => {
      const a = markPts[mi];
      if (!a) return;
      for (const u of k.uses) {
        const b = pts[u.paper];
        if (!b) continue;
        const on = (sel?.kind === "mark" && sel.index === mi) || (hov?.kind === "mark" && hov.index === mi);
        ctx.strokeStyle = c.muted;
        ctx.globalAlpha = (on ? 0.9 : 0.28) * fade((a.z + b.z) / 2);
        ctx.lineWidth = on ? 1.4 : 0.8;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }
    });
    ctx.setLineDash([]);

    // Edges, coloured by kind.
    m.edges.forEach((e, i) => {
      if (hidden().has(e.kind)) return;
      const a = pts[index.get(e.a) ?? -1];
      const b = pts[index.get(e.b) ?? -1];
      if (!a || !b) return;
      const on = near(e, i);
      ctx.strokeStyle = KIND_COLOUR[e.kind];
      ctx.globalAlpha = (on ? 1 : 0.35 + 0.45 * e.confidence) * fade((a.z + b.z) / 2) * (sel && !on ? 0.45 : 1);
      ctx.lineWidth = (1 + 3 * e.confidence) * ((a.scale + b.scale) / 2) * (on ? 1.6 : 1);
      if (e.kind === "related") ctx.setLineDash([5, 4]);
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      // A slight bow, so edges that cross are told apart.
      const mx = (a.x + b.x) / 2 + (b.y - a.y) * 0.06;
      const my = (a.y + b.y) / 2 - (b.x - a.x) * 0.06;
      ctx.quadraticCurveTo(mx, my, b.x, b.y);
      ctx.stroke();
      ctx.setLineDash([]);
      segments.push({ index: i, a, b });
    });
    ctx.globalAlpha = 1;

    // Papers and marks, far first, with their labels.
    hits = [];
    type Item = { z: number; draw: () => void };
    const items: Item[] = [];
    m.papers.forEach((p, i) => {
      const q = pts[i];
      if (!q) return;
      const deg = degree().get(p.paper) ?? 0;
      const rad = (5 + Math.min(6, deg * 1.2)) * q.scale;
      const field = p.field ?? null;
      const hue = field === null ? null : (FIELD_HUES[field % FIELD_HUES.length] ?? 212);
      const isOn = (sel?.kind === "paper" && sel.index === i) || (hov?.kind === "paper" && hov.index === i) || (focusIndex() === i && document.activeElement === canvas);
      hits.push({ id: `p${i}`, x: q.x, y: q.y, r: rad, z: q.z });
      items.push({
        z: q.z,
        draw: () => {
          ctx.globalAlpha = fade(q.z);
          const g = ctx.createRadialGradient(q.x - rad * 0.35, q.y - rad * 0.35, rad * 0.1, q.x, q.y, rad);
          const base = hue === null ? "hsl(220, 8%, 62%)" : `hsl(${hue}, 70%, 52%)`;
          g.addColorStop(0, hue === null ? "hsl(220, 10%, 88%)" : `hsl(${hue}, 80%, 82%)`);
          g.addColorStop(1, base);
          ctx.fillStyle = g;
          ctx.beginPath();
          ctx.arc(q.x, q.y, rad, 0, Math.PI * 2);
          ctx.fill();
          if (isOn) {
            ctx.strokeStyle = c.accent;
            ctx.lineWidth = 2.5;
            ctx.stroke();
          }
          if (isOn || deg >= 3 || m.papers.length <= 12) {
            const label = title(p.paper);
            ctx.font = `${isOn ? 600 : 400} ${Math.round(11 * Math.min(1.25, q.scale))}px system-ui, sans-serif`;
            ctx.textAlign = "center";
            ctx.fillStyle = c.fg;
            ctx.globalAlpha = isOn ? 1 : fade(q.z) * 0.85;
            ctx.fillText(label.length > 46 ? `${label.slice(0, 44)}…` : label, q.x, q.y - rad - 5);
          }
          ctx.globalAlpha = 1;
        },
      });
    });
    m.marks.forEach((k, i) => {
      const q = markPts[i];
      if (!q) return;
      const s = 6 * q.scale;
      const isOn = (sel?.kind === "mark" && sel.index === i) || (hov?.kind === "mark" && hov.index === i);
      hits.push({ id: `m${i}`, x: q.x, y: q.y, r: s, z: q.z });
      items.push({
        z: q.z,
        draw: () => {
          ctx.globalAlpha = fade(q.z);
          ctx.fillStyle = k.kind === "equation" ? KIND_COLOUR.same_equation : KIND_COLOUR.same_method;
          ctx.beginPath();
          ctx.moveTo(q.x, q.y - s);
          ctx.lineTo(q.x + s, q.y);
          ctx.lineTo(q.x, q.y + s);
          ctx.lineTo(q.x - s, q.y);
          ctx.closePath();
          ctx.fill();
          ctx.strokeStyle = c.bg;
          ctx.lineWidth = 1.5;
          ctx.stroke();
          ctx.font = `${isOn ? 600 : 500} italic ${Math.round(10.5 * Math.min(1.2, q.scale))}px system-ui, sans-serif`;
          ctx.textAlign = "left";
          ctx.fillStyle = c.fg;
          ctx.globalAlpha = isOn ? 1 : fade(q.z) * 0.75;
          ctx.fillText(k.name.length > 32 ? `${k.name.slice(0, 30)}…` : k.name, q.x + s + 4, q.y + 3);
          ctx.globalAlpha = 1;
        },
      });
    });
    for (const it of backToFront(items)) it.draw();

    // Field names, on top.
    for (const cl of clouds) {
      const hue = FIELD_HUES[cl.i % FIELD_HUES.length] ?? 212;
      const rad = Math.max(30, cl.f.radius * r * cl.scale * 1.1);
      ctx.font = "600 12px system-ui, sans-serif";
      ctx.textAlign = "center";
      ctx.fillStyle = `hsl(${hue}, 60%, 45%)`;
      ctx.globalAlpha = 0.9;
      ctx.fillText(cl.f.name, cl.x, cl.y - rad * 0.75);
    }
    ctx.globalAlpha = 1;
  };

  // Turning slowly until touched; drawing on every change.
  let frame = 0;
  const tick = (): void => {
    if (spinning()) setCamera((c) => ({ ...c, yaw: c.yaw + 0.0025 }));
    draw();
    frame = requestAnimationFrame(tick);
  };
  onMount(() => {
    const ro = new ResizeObserver(() => {
      const r = canvas.getBoundingClientRect();
      size = { w: Math.max(200, r.width), h: Math.max(200, r.height) };
      draw();
    });
    ro.observe(canvas);
    frame = requestAnimationFrame(tick);
    onCleanup(() => {
      ro.disconnect();
      cancelAnimationFrame(frame);
    });
  });
  createEffect(() => {
    map();
    camera();
    hidden();
    draw();
  });

  // Pointer: drag turns, wheel comes closer, hover names, click opens the box.
  let drag: { x: number; y: number; moved: boolean } | null = null;
  const local = (e: PointerEvent | WheelEvent | MouseEvent): { x: number; y: number } => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const under = (x: number, y: number): Picked => {
    const id = pick(x, y, hits);
    if (id) return id.startsWith("p") ? { kind: "paper", index: Number(id.slice(1)) } : { kind: "mark", index: Number(id.slice(1)) };
    let best: { d: number; index: number } | null = null;
    for (const s of segments) {
      const d = toSegment(x, y, s.a, s.b);
      if (d < 6 && (!best || d < best.d)) best = { d, index: s.index };
    }
    return best ? { kind: "edge", index: best.index } : null;
  };
  const down = (e: PointerEvent): void => {
    setSpinning(false);
    drag = { ...local(e), moved: false };
    canvas.setPointerCapture(e.pointerId);
  };
  const move = (e: PointerEvent): void => {
    const p = local(e);
    if (drag) {
      const dx = p.x - drag.x;
      const dy = p.y - drag.y;
      if (Math.abs(dx) + Math.abs(dy) > 2) drag.moved = true;
      if (drag.moved) {
        setCamera((c) => clamp({ ...c, yaw: c.yaw + dx * 0.008, pitch: c.pitch + dy * 0.008 }));
        drag = { ...p, moved: true };
      }
      return;
    }
    setHover(under(p.x, p.y));
    canvas.style.cursor = hover() ? "pointer" : "grab";
  };
  const up = (e: PointerEvent): void => {
    const was = drag;
    drag = null;
    if (was && !was.moved) {
      const p = local(e);
      setPicked(under(p.x, p.y));
    }
  };
  const wheel = (e: WheelEvent): void => {
    e.preventDefault();
    setSpinning(false);
    setCamera((c) => clamp({ ...c, zoom: c.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1) }));
  };
  const keys = (e: KeyboardEvent): void => {
    const n = map()?.papers.length ?? 0;
    if (!n) return;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") setFocusIndex((i) => (i + 1) % n);
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") setFocusIndex((i) => (i - 1 + n) % n);
    else if (e.key === "Enter") setPicked({ kind: "paper", index: focusIndex() });
    else if (e.key === "Escape") setPicked(null);
    else return;
    e.preventDefault();
    setSpinning(false);
  };

  const toggleKind = (k: EdgeKind): void => {
    setHidden((h) => (h.has(k) ? new Set([...h].filter((x) => x !== k)) : new Set([...h, k])));
  };
  const hoverText = (): string => {
    const m = map();
    const h = hover();
    if (!m || !h) return "";
    if (h.kind === "paper") return title(m.papers[h.index]?.paper ?? "");
    if (h.kind === "mark") return m.marks[h.index]?.names.join(" · ") ?? "";
    const e = m.edges[h.index];
    return e ? `${kindLabel(e.kind)} · ${strength(e.confidence)} — ${title(e.a)} ↔ ${title(e.b)}` : "";
  };

  return (
    <section class="map-view" aria-label={t("map.title")} ref={box}>
      <header class="map-head">
        <div class="map-title">
          <h2>{t("map.title")}</h2>
          <span class="muted small">
            {props.scope} · {t("map.count", { n: map()?.papers.length ?? 0, e: map()?.edges.length ?? 0 })}
          </span>
        </div>
        <div class="map-tools">
          <Show when={(map()?.not_profiled.length ?? 0) > 0}>
            <Button icon="network" disabled={reading()} onClick={() => void readMissing()}>
              {reading() ? t("connections.finding") : t("map.read_missing", { n: map()?.not_profiled.length ?? 0 })}
            </Button>
          </Show>
          <Button icon="history" onClick={() => (setCamera(DEFAULT_CAMERA), setSpinning(true))}>
            {t("map.reset")}
          </Button>
        </div>
      </header>
      <div class="map-stage">
        <Show when={map.error}>
          <p class="error">{map.error instanceof BusError ? map.error.message : String(map.error)}</p>
        </Show>
        <Show when={map() && map()?.papers.length === 0}>
          <p class="muted map-empty">{t("map.empty")}</p>
        </Show>
        <canvas
          ref={canvas}
          class="map-canvas"
          tabIndex={0}
          aria-label={t("map.canvas_label")}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerLeave={() => setHover(null)}
          onWheel={wheel}
          onKeyDown={keys}
        />
        <Show when={hoverText()}>
          <div class="map-hover-text">{hoverText()}</div>
        </Show>
        <div class="map-legend" aria-label={t("map.legend")}>
          <For each={kinds()}>
            {(k) => (
              <button type="button" class="map-legend-item" aria-pressed={!hidden().has(k)} onClick={() => toggleKind(k)}>
                <span class="map-swatch" style={{ background: KIND_COLOUR[k] }} />
                {kindLabel(k)}
              </button>
            )}
          </For>
          <Show when={(map()?.marks.length ?? 0) > 0}>
            <span class="map-legend-item static">
              <span class="map-diamond" style={{ background: KIND_COLOUR.same_method }} />
              {t("map.shared_marks")}
            </span>
          </Show>
        </div>
        <Show when={picked() && map()}>
          <div class="map-box" role="dialog" aria-label={t("map.details")}>
            <button type="button" class="map-box-close" aria-label={t("common.close")} onClick={() => setPicked(null)}>
              <Icon name="x" size={14} />
            </button>
            <Details picked={picked()} map={map() as LibraryMap} title={title} onPick={setPicked} onOpen={(id) => {
              const p = byId().get(id);
              if (p) props.onOpen(p);
            }} />
          </div>
        </Show>
      </div>
      {/* The same map as a list, for a screen reader. */}
      <ul class="sr-only">
        <For each={map()?.papers ?? []}>
          {(p) => (
            <li>
              {title(p.paper)}:{" "}
              {(map()?.edges ?? [])
                .filter((e) => e.a === p.paper || e.b === p.paper)
                .map((e) => `${kindLabel(e.kind)} ${title(e.a === p.paper ? e.b : e.a)}`)
                .join("; ")}
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}

function Details(props: { picked: Picked; map: LibraryMap; title: (id: string) => string; onPick: (p: Picked) => void; onOpen: (id: string) => void }): JSX.Element {
  return (
    <Show when={props.picked} keyed>
      {(p) => (
        <>
          <Show when={p.kind === "paper"}>
            <PaperBox index={p.index} map={props.map} title={props.title} onPick={props.onPick} onOpen={props.onOpen} />
          </Show>
          <Show when={p.kind === "edge"}>
            <EdgeBox edge={props.map.edges[p.index] as Edge} title={props.title} onOpen={props.onOpen} />
          </Show>
          <Show when={p.kind === "mark"}>
            <MarkBox mark={props.map.marks[p.index] as MapMark} map={props.map} title={props.title} onOpen={props.onOpen} />
          </Show>
        </>
      )}
    </Show>
  );
}

function PaperBox(props: { index: number; map: LibraryMap; title: (id: string) => string; onPick: (p: Picked) => void; onOpen: (id: string) => void }): JSX.Element {
  const p = (): LibraryMap["papers"][number] | undefined => props.map.papers[props.index];
  const field = (): string | null => {
    const f = p()?.field;
    return f === undefined || f === null ? null : (props.map.fields[f]?.name ?? null);
  };
  const edges = (): { e: Edge; i: number }[] => props.map.edges.map((e, i) => ({ e, i })).filter(({ e }) => e.a === p()?.paper || e.b === p()?.paper);
  return (
    <div class="map-box-body">
      <h3>{props.title(p()?.paper ?? "")}</h3>
      <Show when={field()}>
        <p class="muted small">{t("map.in_field", { field: field() ?? "" })}</p>
      </Show>
      <Show when={edges().length} fallback={<p class="muted small">{t("map.no_edges")}</p>}>
        <ul class="map-box-list">
          <For each={edges()}>
            {({ e, i }) => (
              <li>
                <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "edge", index: i })}>
                  <span class="map-swatch" style={{ background: KIND_COLOUR[e.kind] }} />
                  <span>
                    <strong>{kindLabel(e.kind)}</strong> · {props.title(e.a === p()?.paper ? e.b : e.a)}
                  </span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Button icon="book-open" onClick={() => props.onOpen(p()?.paper ?? "")}>
        {t("connections.open")}
      </Button>
    </div>
  );
}

function EdgeBox(props: { edge: Edge; title: (id: string) => string; onOpen: (id: string) => void }): JSX.Element {
  // The model is asked once for each connection; the engine keeps the sentence.
  const [why] = createResource(
    () => props.edge.id,
    async (id) => {
      try {
        const e = await explain(id);
        return { text: e.explanation ?? t("connections.no_explanation"), failed: false };
      } catch (err) {
        const kind = err instanceof BusError ? (err.error.code === "failed" ? err.error.kind : err.error.code) : "";
        return { text: kind === "no_model" ? t("map.no_model") : String(err), failed: true };
      }
    },
  );
  const side = (s: string): string => (s === "a" ? props.title(props.edge.a) : s === "b" ? props.title(props.edge.b) : t("connections.quote_pack"));
  return (
    <div class="map-box-body">
      <p class="map-box-kind" style={{ color: KIND_COLOUR[props.edge.kind] }}>
        <span class="map-swatch" style={{ background: KIND_COLOUR[props.edge.kind] }} />
        {kindLabel(props.edge.kind)} · {strength(props.edge.confidence)}
      </p>
      <h3>
        {props.title(props.edge.a)} ↔ {props.title(props.edge.b)}
      </h3>
      <div class="map-why" aria-live="polite">
        <Show when={!why.loading} fallback={<p class="muted">{t("connections.explaining")}</p>}>
          <p classList={{ muted: why()?.failed }}>{why()?.text}</p>
        </Show>
      </div>
      <ul class="connected-quotes">
        <For each={props.edge.evidence ?? []}>
          {(q) => (
            <li>
              <span class="muted small">{side(q.side)}</span>
              <blockquote>{q.quote}</blockquote>
            </li>
          )}
        </For>
      </ul>
      <div class="connected-actions">
        <Button icon="book-open" onClick={() => props.onOpen(props.edge.a)}>
          {t("map.open_a")}
        </Button>
        <Button icon="book-open" onClick={() => props.onOpen(props.edge.b)}>
          {t("map.open_b")}
        </Button>
      </div>
    </div>
  );
}

function MarkBox(props: { mark: MapMark; map: LibraryMap; title: (id: string) => string; onOpen: (id: string) => void }): JSX.Element {
  const others = (): string[] => props.mark.names.filter((n) => n !== props.mark.name);
  return (
    <div class="map-box-body">
      <p class="map-box-kind">{props.mark.kind === "equation" ? t("map.equation") : t("map.method")}</p>
      <h3>{props.mark.name}</h3>
      <Show when={others().length}>
        <p class="small">
          <span class="muted">{t("connections.also_called")}:</span> {others().slice(0, 8).join(" · ")}
        </p>
      </Show>
      <ul class="connected-quotes">
        <For each={props.mark.uses}>
          {(u) => (
            <li>
              <button type="button" class="map-box-link" onClick={() => props.onOpen(props.map.papers[u.paper]?.paper ?? "")}>
                <strong>{props.title(props.map.papers[u.paper]?.paper ?? "")}</strong>
                <span class="muted small"> · p. {u.page}</span>
              </button>
              <blockquote>{u.quote}</blockquote>
            </li>
          )}
        </For>
      </ul>
    </div>
  );
}
