// Discover from one paper (design connections-2026-12-16 §18, §18.7, §17.5): its own
// bibliography, its references and the works citing it, as many levels as chosen; the works most
// alike to it are kept. They are drawn flat by default, like the library map: works close in
// meaning sit together, in shaded groups named by what they share, coloured by kind, sized by
// citations, each with a short name that covers no other. The pane beside it lists the groups and
// the works already in the library; a work chosen shows how it was reached, its abstract, what
// it is closest to and how to open or add it. 3D is one click away.

import type { DiscoveredWork, Discovery, WorkKind } from "@electropaper/bindings";
import { BusError } from "@electropaper/bindings";
import type { MessageKey } from "@electropaper/kit";
import { Button, Icon, IconButton, Segmented, showToast, t } from "@electropaper/kit";
import { For, type JSX, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";

import { bus, cancelCall, onBusEvent, openExternal } from "../host";
import { byline, fetchCopy, openPaper } from "../references/state";
import { KIND_COLOUR, byWeight, capital, kindsPresent, mostCited, workLabel, workRadius } from "./discoverLook";
import { flatOf, isDark, legendRect } from "./MapView";
import { type Camera, DEFAULT_CAMERA, clamp, pick, project } from "./scene";
import { FITTED, type Pt, type View, fitTo, hull, placeLabels, shortTitle, toScreen, zoomAt } from "./view2d";


/** How a work is linked to the paper, in words. */
export function reachedText(d: Discovery, i: number, title: (k: number) => string): string {
  const w = d.works[i];
  if (!w || w.level === 0) return t("discover.this_paper");
  if (w.level === 1) return w.reached === "reference" ? t("discover.cited_by_paper") : t("discover.cites_paper");
  const via = w.via ?? 0;
  return t(w.reached === "reference" ? "discover.reference_of" : "discover.citing_of", { level: w.level, via: title(via) });
}

type Picked = { kind: "work"; index: number } | { kind: "group"; index: number } | null;
type Mode = "flat" | "depth";

const stored = (): Mode => {
  try {
    return globalThis.localStorage?.getItem("ep.discover-mode") === "depth" ? "depth" : "flat";
  } catch {
    return "flat";
  }
};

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
      setView(FITTED);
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
  const label = (i: number): string => {
    const w = found()?.works[i]?.work;
    return w ? workLabel(w) : "";
  };
  /** A group's name; a group whose works share no words is named by its most cited work. */
  const groupName = (g: number): string => {
    const d = found();
    const c = d?.clusters[g];
    if (!d || !c) return "";
    if (c.name.trim()) return capital(c.name);
    const first = byWeight(d, c.works)[0];
    return t("discover.group_around", { name: first === undefined ? "" : shortTitle(title(first), 36) });
  };

  const [mode, setModeSignal] = createSignal<Mode>(stored());
  const setMode = (m: Mode): void => {
    setModeSignal(m);
    try {
      globalThis.localStorage?.setItem("ep.discover-mode", m);
    } catch {
      // Not kept; the choice holds while the view is open.
    }
    setSpinning(m === "depth");
  };
  const [view, setView] = createSignal<View>(FITTED);
  const [camera, setCamera] = createSignal<Camera>(DEFAULT_CAMERA);
  const [spinning, setSpinning] = createSignal(mode() === "depth");
  const [hover, setHover] = createSignal<Picked>(null);
  const [picked, setPicked] = createSignal<Picked>(null);
  const [showLinks, setShowLinks] = createSignal(true);
  const [hiddenKinds, setHiddenKinds] = createSignal<ReadonlySet<WorkKind>>(new Set());
  const [query, setQuery] = createSignal("");
  const [focusIndex, setFocusIndex] = createSignal(0);
  const toggleKind = (k: WorkKind): void => {
    setHiddenKinds((h) => (h.has(k) ? new Set([...h].filter((x) => x !== k)) : new Set([...h, k])));
  };
  const matches = createMemo((): ReadonlySet<number> => {
    const q = query().trim().toLowerCase();
    const d = found();
    if (!d || q.length < 2) return new Set();
    return new Set(d.works.flatMap((w, i) => (`${w.work.title} ${(w.work.authors ?? []).join(" ")} ${w.work.year ?? ""}`.toLowerCase().includes(q) ? [i] : [])));
  });
  /** Works lit by what is chosen: a work and its nearest, a group's works, what was found. */
  const lit = createMemo((): ReadonlySet<number> | null => {
    const d = found();
    const s = picked() ?? hover();
    if (!d || !s) return matches().size ? matches() : null;
    if (s.kind === "group") return new Set(d.clusters[s.index]?.works ?? []);
    const out = new Set([s.index]);
    for (const l of d.near) {
      if (l.a === s.index) out.add(l.b);
      if (l.b === s.index) out.add(l.a);
    }
    return out;
  });

  let canvas!: HTMLCanvasElement;
  let box!: HTMLDivElement;
  let legend: HTMLDivElement | undefined;
  let size = { w: 800, h: 560 };
  let hits: { id: string; x: number; y: number; r: number; z: number }[] = [];
  let shown: Pt[] = [];
  const regions = document.createElement("canvas");
  const [sized, setSized] = createSignal(0);

  const placesNow = (d: Discovery): { x: number; y: number; z: number; scale: number }[] => {
    const { w, h } = size;
    if (mode() === "flat") {
      sized();
      const flat = d.works.map(flatOf);
      const f = fitTo(flat, w, h, 60);
      return flat.map((q) => ({ ...toScreen(q, f, view(), w, h), z: 0, scale: 1 }));
    }
    return d.works.map((x) => project([x.at[0] ?? 0, x.at[1] ?? 0, x.at[2] ?? 0], camera(), w, h));
  };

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
    const style = getComputedStyle(box);
    const fg = style.getPropertyValue("--fg").trim() || "#222";
    const muted = style.getPropertyValue("--fg-muted").trim() || "#777";
    const accent = style.getPropertyValue("--accent").trim() || "#4f8cf7";
    const bg = style.getPropertyValue("--bg-sunken").trim() || "#fff";
    const dark = isDark(style.getPropertyValue("--bg").trim());
    const depth = mode() === "depth";
    const fade = (z: number): number => (depth ? Math.max(0.4, Math.min(1, 0.7 + z * 0.35)) : 1);
    const pts = placesNow(d);
    shown = pts;
    const on = lit();
    const sel = picked() ?? hover();
    const focus = sel?.kind === "work" ? sel.index : null;
    const hide = hiddenKinds();
    const visible = (i: number): boolean => i === 0 || !hide.has(d.works[i]?.kind ?? "other");

    // Groups: a soft shape around their works, laid over at low strength.
    if (regions.width !== canvas.width || regions.height !== canvas.height) {
      regions.width = canvas.width;
      regions.height = canvas.height;
    }
    const pad = depth ? 22 : 26;
    const rctx = regions.getContext("2d");
    if (rctx) {
      rctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      rctx.clearRect(0, 0, w, h);
      d.clusters.forEach((c, ci) => {
        const ring = hull(c.works.filter(visible).map((i) => pts[i]).filter((p): p is (typeof pts)[number] => !!p));
        if (!ring.length) return;
        const chosen = sel?.kind === "group" && sel.index === ci;
        rctx.fillStyle = rctx.strokeStyle = dark ? "hsl(220, 12%, 55%)" : "hsl(220, 14%, 55%)";
        rctx.globalAlpha = chosen ? 1 : sel?.kind === "group" ? 0.45 : 0.8;
        rctx.lineJoin = "round";
        rctx.lineWidth = pad * 2;
        rctx.beginPath();
        ring.forEach((p, k) => (k ? rctx.lineTo(p.x, p.y) : rctx.moveTo(p.x, p.y)));
        rctx.closePath();
        rctx.fill();
        rctx.stroke();
      });
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalAlpha = dark ? 0.2 : 0.15;
      ctx.drawImage(regions, 0, 0);
      ctx.restore();
    }

    // Links of meaning: each work with its nearest; those of the work pointed at stand out.
    if (showLinks()) {
      for (const l of d.near) {
        const a = pts[l.a];
        const b = pts[l.b];
        if (!a || !b || !visible(l.a) || !visible(l.b)) continue;
        const mine = focus !== null && (l.a === focus || l.b === focus);
        ctx.strokeStyle = mine ? accent : muted;
        ctx.globalAlpha = (mine ? 0.9 : focus !== null || sel?.kind === "group" ? 0.06 : 0.1 + 0.3 * l.similarity) * fade((a.z + b.z) / 2);
        ctx.lineWidth = mine ? 1.8 : 0.6 + 1.4 * l.similarity;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
    }

    // Works: coloured by kind, sized by citations; the paper ringed in the accent colour, works
    // already in the library ringed.
    hits = [];
    const top = mostCited(d);
    const dots: { x: number; y: number; r: number }[] = [];
    const order = pts.map((q, i) => ({ q, i })).sort((x, y) => x.q.z - y.q.z);
    for (const { q, i } of order) {
      const x = d.works[i];
      if (!x || !visible(i)) continue;
      const rad = workRadius(x.work.cited_by, top, i === 0) * (depth ? q.scale : 1);
      hits.push({ id: `w${i}`, x: q.x, y: q.y, r: rad, z: q.z });
      dots.push({ x: q.x, y: q.y, r: rad + 2 });
      const dim = on !== null && !on.has(i);
      ctx.globalAlpha = (dim ? 0.3 : 1) * fade(q.z);
      ctx.fillStyle = KIND_COLOUR[x.kind];
      ctx.beginPath();
      ctx.arc(q.x, q.y, rad, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = bg;
      ctx.lineWidth = 1.5;
      ctx.stroke();
      if (i === 0 || (x.in_library && x.level > 0)) {
        ctx.strokeStyle = i === 0 ? accent : fg;
        ctx.lineWidth = i === 0 ? 3 : 1.5;
        ctx.beginPath();
        ctx.arc(q.x, q.y, rad + 3.5, 0, Math.PI * 2);
        ctx.stroke();
      }
      const isOn = focus === i || (focusIndex() === i && document.activeElement === canvas) || matches().has(i);
      if (isOn) {
        ctx.strokeStyle = accent;
        ctx.lineWidth = 2.5;
        ctx.beginPath();
        ctx.arc(q.x, q.y, rad + (i === 0 ? 7 : 3), 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
    }

    // Names: groups first, then the paper, the work pointed at, those in the library, the most
    // cited, each only where it covers nothing.
    const blocked = legend ? [legendRect(legend, canvas)] : [];
    ctx.font = "600 12.5px system-ui, sans-serif";
    const groupWishes = d.clusters.flatMap((c, ci) => {
      const ps = c.works
        .filter(visible)
        .map((i) => pts[i])
        .filter((p): p is (typeof pts)[number] => !!p);
      if (!ps.length) return [];
      const text = groupName(ci);
      return [{ id: `g${ci}`, text, x: ps.reduce((s, p) => s + p.x, 0) / ps.length, y: Math.min(...ps.map((p) => p.y)) - pad + 6, r: 0, w: ctx.measureText(text).width, h: 16, must: !depth, above: true }];
    });
    const placedGroups = placeLabels(groupWishes, dots, w, h, blocked);
    ctx.font = "500 11.5px system-ui, sans-serif";
    const rank = (i: number): number => {
      const x = d.works[i];
      return (i === 0 ? 2000 : 0) + (focus === i ? 1000 : 0) + (on?.has(i) ? 500 : 0) + (matches().has(i) ? 400 : 0) + (x?.in_library ? 300 : 0) + (x?.level === 1 ? 20 : 0) + Math.log1p(x?.work.cited_by ?? 0) * 10 + (x?.similarity ?? 0) * 10;
    };
    const wishes = d.works
      .map((_, i) => i)
      .filter((i) => visible(i) && pts[i])
      .sort((a, b) => rank(b) - rank(a))
      .map((i) => {
        const q = pts[i] as (typeof pts)[number];
        const text = i === 0 ? shortTitle(title(0), 48) : label(i);
        const x = d.works[i];
        const rad = x ? workRadius(x.work.cited_by, top, i === 0) * (depth ? q.scale : 1) : 6;
        return { id: `w${i}`, text, x: q.x, y: q.y, r: rad + 2, w: ctx.measureText(text).width, h: 14, must: i === 0 || focus === i };
      });
    const placed = placeLabels(wishes, dots, w, h, [...blocked, ...placedGroups]);
    const texts = new Map([...groupWishes, ...wishes].map((l) => [l.id, l.text]));
    const halo = (text: string, x: number, y: number): void => {
      ctx.strokeStyle = bg;
      ctx.lineWidth = 3.5;
      ctx.lineJoin = "round";
      ctx.strokeText(text, x, y);
      ctx.fillText(text, x, y);
    };
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    for (const l of placed) {
      const i = Number(l.id.slice(1));
      const strongOne = i === 0 || focus === i;
      ctx.font = `${strongOne ? 650 : 500} 11.5px system-ui, sans-serif`;
      ctx.fillStyle = fg;
      ctx.globalAlpha = on !== null && !on.has(i) ? 0.35 : strongOne ? 1 : 0.85;
      halo(texts.get(l.id) ?? "", l.x, l.y + 1);
    }
    ctx.font = "650 12.5px system-ui, sans-serif";
    for (const l of placedGroups) {
      const ci = Number(l.id.slice(1));
      ctx.fillStyle = fg;
      ctx.globalAlpha = sel?.kind === "group" && sel.index !== ci ? 0.45 : 1;
      halo(texts.get(l.id) ?? "", l.x, l.y + 1);
      hits.push({ id: l.id, x: l.x + l.w / 2, y: l.y + l.h / 2, r: Math.max(l.w, l.h) / 2, z: -1 });
    }
    ctx.globalAlpha = 1;
    ctx.textBaseline = "alphabetic";
  };

  // Drawing: on every change; in 3D it turns slowly until touched.
  let frame = 0;
  let dirty = true;
  const tick = (): void => {
    if (mode() === "depth" && spinning() && found()) {
      setCamera((c) => ({ ...c, yaw: c.yaw + 0.0025 }));
      dirty = true;
    }
    if (dirty) {
      dirty = false;
      draw();
    }
    frame = requestAnimationFrame(tick);
  };
  onMount(() => {
    const ro = new ResizeObserver(() => {
      const r = canvas.getBoundingClientRect();
      size = { w: Math.max(200, r.width), h: Math.max(200, r.height) };
      setSized((n) => n + 1);
      dirty = true;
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
    view();
    mode();
    showLinks();
    hiddenKinds();
    hover();
    picked();
    matches();
    focusIndex();
    sized();
    dirty = true;
  });

  // Pointer: drag moves (flat) or turns (3D), the wheel zooms at the pointer, a click chooses.
  let drag: { x: number; y: number; moved: boolean } | null = null;
  const local = (e: MouseEvent): Pt => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const under = (x: number, y: number): Picked => {
    const id = pick(x, y, hits);
    if (!id) return null;
    return { kind: id.startsWith("w") ? "work" : "group", index: Number(id.slice(1)) };
  };
  const zoomBy = (factor: number, at?: Pt): void => {
    if (mode() === "flat") setView((v) => zoomAt(v, factor, at?.x ?? size.w / 2, at?.y ?? size.h / 2, size.w, size.h));
    else setCamera((c) => clamp({ ...c, zoom: c.zoom * factor }));
  };
  const fitView = (): void => {
    setView(FITTED);
    setCamera(DEFAULT_CAMERA);
  };
  const screenOrder = (): number[] =>
    shown
      .map((p, i) => ({ p, i }))
      .sort((a, b) => Math.round(a.p.y / 40) - Math.round(b.p.y / 40) || a.p.x - b.p.x)
      .map((x) => x.i);
  const keys = (e: KeyboardEvent): void => {
    const n = found()?.works.length ?? 0;
    if (!n) return;
    const order = screenOrder();
    const at = order.indexOf(focusIndex());
    if (e.key === "ArrowRight" || e.key === "ArrowDown") setFocusIndex(order[(at + 1) % n] ?? 0);
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") setFocusIndex(order[(at - 1 + n) % n] ?? 0);
    else if (e.key === "Enter") setPicked({ kind: "work", index: focusIndex() });
    else if (e.key === "+" || e.key === "=") zoomBy(1.25);
    else if (e.key === "-") zoomBy(0.8);
    else if (e.key === "0") fitView();
    else return;
    e.preventDefault();
    setSpinning(false);
  };
  const hoverText = (): string => {
    const s = hover();
    const d = found();
    if (!s || !d || drag) return "";
    if (s.kind === "group") return t("discover.group_of", { name: groupName(s.index), n: d.clusters[s.index]?.works.length ?? 0 });
    const w = d.works[s.index]?.work;
    return w ? `${w.title}${w.year ? ` (${w.year})` : ""}` : "";
  };
  const fresh = (): boolean => found() !== null && found()?.levels === Number(levels()) && found()?.per_work === Number(perWork());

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
            if (query()) setQuery("");
            else if (picked() !== null) setPicked(null);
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
            <input class="ep-input map-find" type="search" placeholder={t("discover.find")} aria-label={t("discover.find")} value={query()} onInput={(e) => setQuery(e.currentTarget.value)} onKeyDown={(e) => {
              if (e.key === "Enter") {
                const first = [...matches()][0];
                if (first !== undefined) setPicked({ kind: "work", index: first });
              }
            }} />
            <Show when={query().trim().length >= 2}>
              <span class="muted small" aria-live="polite">
                {t("map.found", { n: matches().size })}
              </span>
            </Show>
            <Segmented label={t("map.view")} value={mode()} onChange={setMode} options={[{ value: "flat", label: t("map.flat") }, { value: "depth", label: t("map.depth") }]} />
            <button type="button" class="map-box-close" aria-label={t("common.close")} onClick={() => props.onClose()}>
              <Icon name="x" size={16} />
            </button>
          </div>
        </header>
        <div class="discover-walk">
          <span class="muted small">{t("discover.levels")}</span>
          <Segmented label={t("discover.levels")} value={levels()} onChange={setLevels} options={[{ value: "1", label: "1" }, { value: "2", label: "2" }, { value: "3", label: "3" }]} />
          <span class="muted small">{t("discover.per_work")}</span>
          <Segmented label={t("discover.per_work")} value={perWork()} onChange={setPerWork} options={[{ value: "5", label: "5" }, { value: "10", label: "10" }, { value: "20", label: "20" }]} />
          <Show when={!running()} fallback={<Button icon="x" onClick={stop}>{t("discover.stop")}</Button>}>
            <Button variant={found() ? "secondary" : "primary"} icon="globe" onClick={() => void run(fresh())}>
              {fresh() ? t("discover.again") : t("discover.run")}
            </Button>
          </Show>
          <Show when={found()}>{(d) => <span class="muted small">{t(d().levels === 1 ? "discover.count_one" : "discover.count", { n: d().works.length - 1, pool: d().pool - 1, b: d().bibliography, l: d().levels })}{d().capped ? ` · ${t("discover.capped")}` : ""}</span>}</Show>
          <Show when={found() && !fresh() && !running()}>
            <span class="small discover-stale">{t("discover.stale", { l: found()?.levels ?? 1, w: found()?.per_work ?? 10 })}</span>
          </Show>
        </div>
        <div class="map-body">
          <div class="map-stage discover-stage">
            <Show when={running()}>
              <p class="map-progress" classList={{ "map-progress-over": !!found() }} aria-live="polite">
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
              aria-label={mode() === "flat" ? t("discover.canvas_label") : t("discover.canvas_label_3d")}
              onPointerDown={(e) => {
                setSpinning(false);
                setHover(null);
                drag = { ...local(e), moved: false };
                canvas.setPointerCapture(e.pointerId);
              }}
              onPointerMove={(e) => {
                const p = local(e);
                if (drag) {
                  const dx = p.x - drag.x;
                  const dy = p.y - drag.y;
                  if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
                  if (drag.moved) {
                    if (mode() === "flat") setView((v) => ({ ...v, x: v.x + dx, y: v.y + dy }));
                    else setCamera((c) => clamp({ ...c, yaw: c.yaw + dx * 0.008, pitch: c.pitch + dy * 0.008 }));
                    drag = { ...p, moved: true };
                  }
                  canvas.style.cursor = "grabbing";
                  return;
                }
                const u = under(p.x, p.y);
                if (JSON.stringify(u) !== JSON.stringify(hover())) setHover(u);
                canvas.style.cursor = u ? "pointer" : "grab";
              }}
              onPointerUp={(e) => {
                const was = drag;
                drag = null;
                canvas.style.cursor = "grab";
                if (was && !was.moved) {
                  const p = local(e);
                  setPicked(under(p.x, p.y));
                }
              }}
              onPointerLeave={() => setHover(null)}
              onWheel={(e) => {
                e.preventDefault();
                setSpinning(false);
                zoomBy(Math.exp(-e.deltaY * 0.0015), local(e));
              }}
              onDblClick={(e) => zoomBy(1.6, local(e))}
              onKeyDown={keys}
            />
            <Show when={hoverText()}>
              <div class="map-hover-text">{hoverText()}</div>
            </Show>
            <Show when={found()}>
              <div class="map-zoom">
                <IconButton icon="zoom-in" size="sm" label={t("map.zoom_in")} onClick={() => zoomBy(1.3)} />
                <IconButton icon="zoom-out" size="sm" label={t("map.zoom_out")} onClick={() => zoomBy(1 / 1.3)} />
                <button type="button" class="map-fit" onClick={fitView}>
                  {t("map.fit")}
                </button>
              </div>
            </Show>
            <Show when={found()}>
              {(d) => (
                <div class="map-legend" ref={legend}>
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
                </div>
              )}
            </Show>
          </div>
          <aside class="map-pane" aria-label={t("map.details")} aria-live="polite">
            <Show when={found()} fallback={<p class="muted small map-pane-body">{t("discover.pane_empty")}</p>}>
              {(d) => (
                <Show when={picked()} keyed fallback={<DiscoverOverview found={d()} groupName={groupName} onPick={setPicked} />}>
                  {(p) => (
                    <div class="map-pane-body">
                      <button type="button" class="map-back" onClick={() => setPicked(null)}>
                        <Icon name="arrow-left" size={14} />
                        {t("map.overview")}
                      </button>
                      <Show when={p.kind === "work" && d().works[p.index]}>
                        {(w) => <WorkPane found={d()} index={p.index} work={w()} text={reachedText(d(), p.index, title)} groupName={groupName} onPick={setPicked} />}
                      </Show>
                      <Show when={p.kind === "group"}>
                        <GroupPane found={d()} index={p.index} name={groupName(p.index)} onPick={setPicked} />
                      </Show>
                    </div>
                  )}
                </Show>
              )}
            </Show>
          </aside>
        </div>
        <ul class="sr-only">
          <For each={found()?.works ?? []}>{(w, i) => <li>{`${w.work.title}: ${reachedText(found() as Discovery, i(), title)}`}</li>}</For>
        </ul>
      </div>
    </div>
  );
}

/** One work in a list of the pane: its kind's colour, its title, its year and citations. */
function WorkLink(props: { found: Discovery; index: number; onPick: (p: Picked) => void }): JSX.Element {
  const w = (): DiscoveredWork | undefined => props.found.works[props.index];
  return (
    <li>
      <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "work", index: props.index })}>
        <span class="map-swatch round" classList={{ ringed: !!w()?.in_library }} style={{ background: KIND_COLOUR[w()?.kind ?? "other"] }} />
        <span class="map-link-text">
          <span class="map-edge-title">{shortTitle(w()?.work.title ?? "", 80)}</span>
          <span class="muted small">
            {[workLabel(w()?.work ?? { title: "" }) !== shortTitle(w()?.work.title ?? "", 28) ? workLabel(w()?.work ?? { title: "" }) : w()?.work.year, w()?.work.cited_by !== null && w()?.work.cited_by !== undefined ? t("discover.cited_short", { n: w()?.work.cited_by ?? 0 }) : null, w()?.in_library ? t("discover.legend_library") : null].filter(Boolean).join(" · ")}
          </span>
        </span>
      </button>
    </li>
  );
}

/** The pane with nothing chosen: the groups with their works, and what the library holds. */
function DiscoverOverview(props: { found: Discovery; groupName: (g: number) => string; onPick: (p: Picked) => void }): JSX.Element {
  const loose = (): number[] => byWeight(props.found, props.found.works.flatMap((w, i) => (i > 0 && (w.cluster === null || w.cluster === undefined) ? [i] : [])));
  const inLibrary = (): number[] => props.found.works.flatMap((w, i) => (i > 0 && w.in_library ? [i] : []));
  const references = (): number => props.found.works.filter((w) => w.level === 1 && w.reached === "reference").length;
  const citing = (): number => props.found.works.filter((w) => w.level === 1 && w.reached === "citing").length;
  return (
    <div class="map-pane-body">
      <p class="muted small map-hint">{t("discover.hint")}</p>
      <p class="small">{t("discover.summary", { refs: references(), citing: citing(), lib: inLibrary().length })}</p>
      <Show when={inLibrary().length}>
        <h3 class="map-pane-head">{t("discover.in_library")}</h3>
        <ul class="map-box-list">
          <For each={inLibrary()}>{(i) => <WorkLink found={props.found} index={i} onPick={props.onPick} />}</For>
        </ul>
      </Show>
      <h3 class="map-pane-head">{t("discover.groups")}</h3>
      <Show when={props.found.clusters.length} fallback={<p class="muted small">{t("discover.groups_none")}</p>}>
        <ul class="map-topics">
          <For each={props.found.clusters}>
            {(c, ci) => (
              <li>
                <button type="button" class="map-topic" onClick={() => props.onPick({ kind: "group", index: ci() })}>
                  <span class="map-swatch round" style={{ background: "var(--fg-muted)" }} />
                  <span class="map-topic-name">{props.groupName(ci())}</span>
                  <span class="muted small">{c.works.length}</span>
                </button>
                <ul class="map-topic-papers">
                  <For each={byWeight(props.found, c.works).slice(0, 4)}>
                    {(i) => (
                      <li>
                        <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "work", index: i })}>
                          {shortTitle(props.found.works[i]?.work.title ?? "", 70)}
                        </button>
                      </li>
                    )}
                  </For>
                  <Show when={c.works.length > 4}>
                    <li>
                      <button type="button" class="map-box-link muted" onClick={() => props.onPick({ kind: "group", index: ci() })}>
                        {t("discover.more", { n: c.works.length - 4 })}
                      </button>
                    </li>
                  </Show>
                </ul>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={loose().length}>
        <h4 class="map-pane-sub">{t("discover.loose")}</h4>
        <ul class="map-box-list">
          <For each={loose()}>{(i) => <WorkLink found={props.found} index={i} onPick={props.onPick} />}</For>
        </ul>
      </Show>
    </div>
  );
}

function GroupPane(props: { found: Discovery; index: number; name: string; onPick: (p: Picked) => void }): JSX.Element {
  const c = () => props.found.clusters[props.index];
  return (
    <Show when={c()}>
      {(g) => (
        <>
          <p class="map-box-kind">
            <span class="map-swatch round" style={{ background: "var(--fg-muted)" }} />
            {t("discover.group")}
          </p>
          <h3 class="map-pane-title">{props.name}</h3>
          <p class="muted small">{g().name.trim() ? t("discover.group_named") : t("discover.group_unnamed")}</p>
          <h4 class="map-pane-sub">
            {t("discover.works")} <span class="muted">{g().works.length}</span>
          </h4>
          <ul class="map-box-list">
            <For each={byWeight(props.found, g().works)}>{(i) => <WorkLink found={props.found} index={i} onPick={props.onPick} />}</For>
          </ul>
        </>
      )}
    </Show>
  );
}

function WorkPane(props: { found: Discovery; index: number; work: DiscoveredWork; text: string; groupName: (g: number) => string; onPick: (p: Picked) => void }): JSX.Element {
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
  /** Its nearest in meaning within the walk, the nearest first. */
  const nearest = (): { i: number; s: number }[] =>
    props.found.near
      .flatMap((l) => (l.a === props.index ? [{ i: l.b, s: l.similarity }] : l.b === props.index ? [{ i: l.a, s: l.similarity }] : []))
      .sort((a, b) => b.s - a.s)
      .slice(0, 6);
  const group = (): number | null => props.work.cluster ?? null;
  return (
    <>
      <p class="map-box-kind" style={{ color: KIND_COLOUR[props.work.kind] }}>
        <span class="map-swatch round" style={{ background: KIND_COLOUR[props.work.kind] }} />
        {t(`discover.kind.${props.work.kind}` as MessageKey)}
        <Show when={props.work.level > 0}>
          <span class="muted"> · {t("discover.alike", { n: Math.round(props.work.similarity * 100) })}</span>
        </Show>
      </p>
      <h3 class="map-pane-title">{w().title}</h3>
      <p class="muted small">{byline(w() as Parameters<typeof byline>[0])}</p>
      <p class="small">{props.text}</p>
      <Show when={group() !== null}>
        <button type="button" class="map-chip" onClick={() => props.onPick({ kind: "group", index: group() ?? 0 })}>
          <span class="map-swatch round" style={{ background: "var(--fg-muted)" }} />
          {props.groupName(group() ?? 0)}
        </button>
      </Show>
      <Show when={w().cited_by !== null && w().cited_by !== undefined}>
        <p class="small">{t("discover.cited_times", { n: w().cited_by ?? 0 })}</p>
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
      <Show when={w().abstract}>
        <h4 class="map-pane-sub">{t("discover.abstract")}</h4>
        <p class="map-abstract">{w().abstract}</p>
      </Show>
      <Show when={nearest().length}>
        <h4 class="map-pane-sub">{t("discover.nearest")}</h4>
        <ul class="map-box-list">
          <For each={nearest()}>{(n) => <WorkLink found={props.found} index={n.i} onPick={props.onPick} />}</For>
        </ul>
      </Show>
    </>
  );
}
