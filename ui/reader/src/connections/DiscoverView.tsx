// Discover from one paper (design connections-2026-12-16 §18, §18.7): its own bibliography, its
// references and the works citing it, as many levels as chosen; the works most alike to it are
// kept and drawn in 3D, coloured by kind, sized by citations, linked to their nearest in meaning.

import type { DiscoveredWork, Discovery, WorkKind } from "@electropaper/bindings";
import { BusError } from "@electropaper/bindings";
import type { MessageKey } from "@electropaper/kit";
import { Button, Icon, Segmented, showToast, t } from "@electropaper/kit";
import { For, type JSX, Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";

import { bus, cancelCall, onBusEvent, openExternal } from "../host";
import { byline, fetchCopy, openPaper } from "../references/state";
import { KIND_COLOUR, kindsPresent, mostCited, workRadius } from "./discoverLook";
import { type Camera, DEFAULT_CAMERA, type Hittable, backToFront, clamp, fade, pick, project } from "./scene";

const CLUSTER_HUES = [212, 150, 32, 280, 350, 190, 60, 0];

/** How a work is linked to the paper, in words. */
export function reachedText(d: Discovery, i: number, title: (k: number) => string): string {
  const w = d.works[i];
  if (!w || w.level === 0) return t("discover.this_paper");
  if (w.level === 1) return w.reached === "reference" ? t("discover.cited_by_paper") : t("discover.cites_paper");
  const via = w.via ?? 0;
  return t(w.reached === "reference" ? "discover.reference_of" : "discover.citing_of", { level: w.level, via: title(via) });
}

export function DiscoverView(props: { paper: { id: string; title?: string | null; original_name?: string }; onClose: () => void }): JSX.Element {
  const [levels, setLevels] = createSignal<"1" | "2" | "3">("1");
  const [perWork, setPerWork] = createSignal<"5" | "10" | "20">("10");
  const [found, setFound] = createSignal<Discovery | null>(null);
  const [running, setRunning] = createSignal(false);
  const [progress, setProgress] = createSignal<{ level: number; read: number; works: number } | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  let callId: string | null = null;

  const run = async (again: boolean): Promise<void> => {
    setRunning(true);
    setError(null);
    setProgress(null);
    callId = crypto.randomUUID();
    try {
      const d = await bus("connections.discover", { paper: props.paper.id, levels: Number(levels()), per_work: Number(perWork()), again, kept_only: false }, { id: callId });
      setFound(d);
      setPicked(null);
    } catch (e) {
      const code = e instanceof BusError ? (e.error.code === "failed" ? e.error.kind : e.error.code) : "";
      if (code !== "cancelled") setError(code === "network_off" ? t("discover.network_off") : e instanceof Error ? e.message : String(e));
    } finally {
      setRunning(false);
      callId = null;
    }
  };
  const stop = (): void => {
    if (callId) void cancelCall(callId);
  };
  onMount(() => {
    const off = onBusEvent("connections.discovering", (e) => {
      const d = e.data as { paper: string; level: number; read: number; works: number };
      if (d.paper === props.paper.id) setProgress({ level: d.level, read: d.read, works: d.works });
    });
    onCleanup(() => void off.then((f) => f()));
    // A walk kept before is shown at once (it asks nothing).
    void bus("connections.discover", { paper: props.paper.id, levels: 1, per_work: 10, again: false, kept_only: true })
      .then((d) => {
        if (found() || running()) return;
        setFound(d);
        setLevels(String(d.levels) as "1" | "2" | "3");
        setPerWork(String(d.per_work) as "5" | "10" | "20");
      })
      .catch(() => undefined);
  });

  const title = (i: number): string => found()?.works[i]?.work.title ?? "";
  const [camera, setCamera] = createSignal<Camera>(DEFAULT_CAMERA);
  const [spinning, setSpinning] = createSignal(true);
  const [hover, setHover] = createSignal<number | null>(null);
  const [picked, setPicked] = createSignal<number | null>(null);
  const [showLinks, setShowLinks] = createSignal(true);
  const [hiddenKinds, setHiddenKinds] = createSignal<ReadonlySet<WorkKind>>(new Set());
  const toggleKind = (k: WorkKind): void => {
    setHiddenKinds((h) => (h.has(k) ? new Set([...h].filter((x) => x !== k)) : new Set([...h, k])));
  };

  let canvas!: HTMLCanvasElement;
  let box!: HTMLDivElement;
  let size = { w: 800, h: 560 };
  let hits: Hittable[] = [];

  const draw = (): void => {
    const d = found();
    const ctx = canvas?.getContext("2d");
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const { w, h } = size;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    if (!d) return;
    const cam = camera();
    const style = getComputedStyle(box);
    const fg = style.getPropertyValue("--fg").trim() || "#222";
    const muted = style.getPropertyValue("--fg-muted").trim() || "#777";
    const accent = style.getPropertyValue("--accent").trim() || "#4f8cf7";
    const at = (p: readonly number[]) => project([p[0] ?? 0, p[1] ?? 0, p[2] ?? 0], cam, w, h);
    const r = Math.min(w, h) * 0.4;

    const clouds = backToFront(d.clusters.map((c, i) => ({ c, i, ...at(c.centre) })));
    for (const cl of clouds) {
      const hue = CLUSTER_HUES[cl.i % CLUSTER_HUES.length] ?? 212;
      const rad = Math.max(30, cl.c.radius * r * cl.scale * 1.1);
      const g = ctx.createRadialGradient(cl.x, cl.y, rad * 0.1, cl.x, cl.y, rad);
      g.addColorStop(0, `hsla(${hue}, 60%, 58%, 0.14)`);
      g.addColorStop(0.6, `hsla(${hue}, 60%, 58%, 0.06)`);
      g.addColorStop(1, `hsla(${hue}, 75%, 58%, 0)`);
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.arc(cl.x, cl.y, rad, 0, Math.PI * 2);
      ctx.fill();
    }

    const pts = d.works.map((x) => at(x.at));
    const on = picked() ?? hover();
    const hide = hiddenKinds();
    const shown = (i: number): boolean => i === 0 || !hide.has(d.works[i]?.kind ?? "other");
    const top = mostCited(d);
    // Links of meaning: each work with its nearest; stronger is darker.
    if (showLinks()) {
      for (const l of d.near) {
        const a = pts[l.a];
        const b = pts[l.b];
        if (!a || !b || !shown(l.a) || !shown(l.b)) continue;
        const lit = on !== null && (l.a === on || l.b === on);
        ctx.strokeStyle = lit ? accent : muted;
        ctx.globalAlpha = (lit ? 0.9 : 0.12 + 0.35 * l.similarity) * fade((a.z + b.z) / 2);
        ctx.lineWidth = (lit ? 1.8 : 0.6 + 1.6 * l.similarity) * ((a.scale + b.scale) / 2);
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }
    }
    ctx.globalAlpha = 1;

    hits = [];
    let label: { text: string; x: number; y: number } | null = null;
    const order = backToFront(d.works.map((x, i) => ({ x, i, z: pts[i]?.z ?? 0 })));
    for (const { x, i } of order) {
      const q = pts[i];
      if (!q || !shown(i)) continue;
      const rad = workRadius(x.work.cited_by, top, i === 0) * q.scale;
      hits.push({ id: String(i), x: q.x, y: q.y, r: rad, z: q.z });
      const colour = KIND_COLOUR[x.kind];
      const lit = on === i;
      ctx.globalAlpha = fade(q.z) * (on === null || lit ? 0.95 : 0.75);
      const g = ctx.createRadialGradient(q.x - rad * 0.35, q.y - rad * 0.35, rad * 0.1, q.x, q.y, rad);
      g.addColorStop(0, "rgba(255,255,255,0.7)");
      g.addColorStop(0.3, colour);
      g.addColorStop(1, colour);
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.arc(q.x, q.y, rad, 0, Math.PI * 2);
      ctx.fill();
      if (i === 0 || (x.in_library && x.level > 0)) {
        ctx.strokeStyle = i === 0 ? accent : fg;
        ctx.lineWidth = i === 0 ? 3 : 1.5;
        ctx.beginPath();
        ctx.arc(q.x, q.y, rad + 3, 0, Math.PI * 2);
        ctx.stroke();
      }
      if (lit) {
        ctx.strokeStyle = accent;
        ctx.lineWidth = 2.5;
        ctx.beginPath();
        ctx.arc(q.x, q.y, rad + 1.5, 0, Math.PI * 2);
        ctx.stroke();
        const text = x.work.year ? `${x.work.title} (${x.work.year})` : x.work.title;
        label = { text: text.length > 70 ? `${text.slice(0, 68)}…` : text, x: q.x, y: q.y - rad - 8 };
      }
      ctx.globalAlpha = 1;
    }
    // The one name shown: the work under the pointer or whose box is open, on a plate.
    if (label) {
      ctx.font = "600 12px system-ui, sans-serif";
      ctx.textAlign = "center";
      const wText = ctx.measureText(label.text).width;
      ctx.fillStyle = style.getPropertyValue("--bg").trim() || "#fff";
      ctx.globalAlpha = 0.92;
      ctx.fillRect(label.x - wText / 2 - 6, label.y - 14, wText + 12, 19);
      ctx.globalAlpha = 1;
      ctx.fillStyle = fg;
      ctx.fillText(label.text, label.x, label.y);
    }
    for (const cl of clouds) {
      const hue = CLUSTER_HUES[cl.i % CLUSTER_HUES.length] ?? 212;
      const rad = Math.max(30, cl.c.radius * r * cl.scale * 1.1);
      ctx.font = "600 11px system-ui, sans-serif";
      ctx.textAlign = "center";
      ctx.fillStyle = `hsl(${hue}, 45%, 55%)`;
      ctx.globalAlpha = 0.7;
      ctx.fillText(cl.c.name, cl.x, cl.y - rad * 0.75);
    }
    ctx.globalAlpha = 1;
  };

  let frame = 0;
  const tick = (): void => {
    if (spinning() && found()) setCamera((c) => ({ ...c, yaw: c.yaw + 0.0025 }));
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
    found();
    camera();
    showLinks();
    hiddenKinds();
    hover();
    picked();
    draw();
  });

  let drag: { x: number; y: number; moved: boolean } | null = null;
  const local = (e: MouseEvent): { x: number; y: number } => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const under = (x: number, y: number): number | null => {
    const id = pick(x, y, hits);
    return id === null ? null : Number(id);
  };

  const keys = (e: KeyboardEvent): void => {
    const n = found()?.works.length ?? 0;
    if (!n) return;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") setPicked((i) => ((i ?? -1) + 1) % n);
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") setPicked((i) => ((i ?? 1) - 1 + n) % n);
    else return;
    e.preventDefault();
    setSpinning(false);
  };

  return (
    <div class="ep-scrim" onPointerDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div
        class="ep-dialog discover-dialog"
        data-size="wide"
        role="dialog"
        aria-modal="true"
        aria-label={t("discover.title")}
        ref={box}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            if (picked() !== null) setPicked(null);
            else props.onClose();
          }
        }}
      >
        <header class="map-head">
          <div class="map-title">
            <h2>{t("discover.title")}</h2>
            <span class="muted small">{props.paper.title ?? props.paper.original_name ?? ""}</span>
          </div>
          <div class="map-tools">
            <span class="muted small">{t("discover.levels")}</span>
            <Segmented label={t("discover.levels")} value={levels()} onChange={setLevels} options={[{ value: "1", label: "1" }, { value: "2", label: "2" }, { value: "3", label: "3" }]} />
            <span class="muted small">{t("discover.per_work")}</span>
            <Segmented label={t("discover.per_work")} value={perWork()} onChange={setPerWork} options={[{ value: "5", label: "5" }, { value: "10", label: "10" }, { value: "20", label: "20" }]} />
            <Show when={!running()} fallback={<Button icon="x" onClick={stop}>{t("discover.stop")}</Button>}>
              <Button variant="primary" icon="globe" onClick={() => void run(found() !== null && found()?.levels === Number(levels()) && found()?.per_work === Number(perWork()))}>
                {found() !== null && found()?.levels === Number(levels()) && found()?.per_work === Number(perWork()) ? t("discover.again") : t("discover.run")}
              </Button>
            </Show>
            <button type="button" class="map-box-close" aria-label={t("common.close")} onClick={() => props.onClose()}>
              <Icon name="x" size={16} />
            </button>
          </div>
        </header>
        <div class="map-stage discover-stage">
          <Show when={running()}>
            <p class="map-progress" aria-live="polite">
              {progress() ? t("discover.progress", { level: progress()?.level ?? 1, read: progress()?.read ?? 0, works: progress()?.works ?? 0 }) : t("discover.starting")}
            </p>
          </Show>
          <Show when={error()}>
            <p class="error map-empty">{error()}</p>
          </Show>
          <Show when={!found() && !running() && !error()}>
            <p class="muted map-empty">{t("discover.intro")}</p>
          </Show>
          <canvas
            ref={canvas}
            class="map-canvas"
            tabIndex={0}
            aria-label={t("discover.canvas_label")}
            onPointerDown={(e) => {
              setSpinning(false);
              drag = { ...local(e), moved: false };
              canvas.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => {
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
              canvas.style.cursor = hover() !== null ? "pointer" : "grab";
            }}
            onPointerUp={(e) => {
              const was = drag;
              drag = null;
              if (was && !was.moved) {
                const p = local(e);
                setPicked(under(p.x, p.y));
              }
            }}
            onPointerLeave={() => setHover(null)}
            onWheel={(e) => {
              e.preventDefault();
              setSpinning(false);
              setCamera((c) => clamp({ ...c, zoom: c.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1) }));
            }}
            onKeyDown={keys}
          />
          <Show when={hover() !== null && found()}>
            <div class="map-hover-text">{title(hover() ?? 0)}</div>
          </Show>
          <Show when={found()}>
            {(d) => (
              <div class="map-legend">
                <For each={kindsPresent(d())}>
                  {(k) => (
                    <button type="button" class="map-legend-item" aria-pressed={!hiddenKinds().has(k.kind)} onClick={() => toggleKind(k.kind)}>
                      <span class="map-swatch round" style={{ background: KIND_COLOUR[k.kind] }} />
                      {t(`discover.kind.${k.kind}` as MessageKey)} <span class="muted">{k.n}</span>
                    </button>
                  )}
                </For>
                <span class="map-legend-item static">
                  <span class="map-swatch ring" />
                  {t("discover.legend_library")}
                </span>
                <button type="button" class="map-legend-item" aria-pressed={showLinks()} onClick={() => setShowLinks((v) => !v)}>
                  {t("discover.legend_links")}
                </button>
                <span class="muted small">
                  {t("discover.count", { n: d().works.length - 1, pool: d().pool - 1, b: d().bibliography, l: d().levels })}
                  {d().capped ? ` · ${t("discover.capped")}` : ""}
                </span>
              </div>
            )}
          </Show>
          <Show when={picked() !== null && found()?.works[picked() ?? 0]}>
            {(w) => (
              <div class="map-box" role="dialog" aria-label={t("map.details")}>
                <button type="button" class="map-box-close" aria-label={t("common.close")} onClick={() => setPicked(null)}>
                  <Icon name="x" size={14} />
                </button>
                <WorkBox work={w()} text={reachedText(found() as Discovery, picked() ?? 0, title)} />
              </div>
            )}
          </Show>
        </div>
        <ul class="sr-only">
          <For each={found()?.works ?? []}>{(w, i) => <li>{`${w.work.title}: ${reachedText(found() as Discovery, i(), title)}`}</li>}</For>
        </ul>
      </div>
    </div>
  );
}

function WorkBox(props: { work: DiscoveredWork; text: string }): JSX.Element {
  const w = (): DiscoveredWork["work"] => props.work.work;
  const [adding, setAdding] = createSignal(false);
  const add = async (): Promise<void> => {
    setAdding(true);
    try {
      const id = await fetchCopy(w() as Parameters<typeof fetchCopy>[0]);
      showToast(t("discover.added"), { label: t("connections.open"), run: () => openPaper(id) });
    } catch (e) {
      showToast(e instanceof BusError ? e.message : String(e));
    } finally {
      setAdding(false);
    }
  };
  return (
    <div class="map-box-body">
      <p class="map-box-kind" style={{ color: KIND_COLOUR[props.work.kind] }}>
        <span class="map-swatch round" style={{ background: KIND_COLOUR[props.work.kind] }} />
        {t(`discover.kind.${props.work.kind}` as MessageKey)}
        <Show when={props.work.level > 0}>
          <span class="muted"> · {t("discover.alike", { n: Math.round(props.work.similarity * 100) })}</span>
        </Show>
      </p>
      <p class="muted small">{props.text}</p>
      <h3>{w().title}</h3>
      <p class="muted small">{byline(w() as Parameters<typeof byline>[0])}</p>
      <Show when={w().cited_by !== null && w().cited_by !== undefined}>
        <p class="small">{t("discover.cited_times", { n: w().cited_by ?? 0 })}</p>
      </Show>
      <Show when={w().abstract}>
        <p class="map-abstract">{w().abstract}</p>
      </Show>
      <div class="connected-actions">
        <Show when={props.work.in_library && props.work.level > 0}>
          <Button icon="book-open" onClick={() => openPaper(props.work.in_library ?? "")}>
            {t("discover.open_in_library")}
          </Button>
        </Show>
        <Show when={!props.work.in_library && w().open_access && w().links?.pdf}>
          <Button icon="file-down" disabled={adding()} onClick={() => void add()}>
            {t("discover.add_copy")}
          </Button>
        </Show>
        <Show when={w().links?.doi ?? w().links?.page}>
          {(u) => (
            <Button variant="quiet" icon="external-link" onClick={() => void openExternal(u())}>
              {t("discover.open_page")}
            </Button>
          )}
        </Show>
      </div>
    </div>
  );
}
