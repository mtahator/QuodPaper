// The library map (design connections-2026-12-16 §17, §17.5): the papers of the folder shown, or
// of the papers selected. Papers about the same thing sit together, in shaded topics named by
// what their papers share; connections are coloured by kind. It is flat by default, fitted to
// the window, moved by dragging and zoomed at the pointer; 3D is one click away. Only the
// strongest links show until a paper is pointed at, and names never cover each other. The pane
// beside it gives the topics, the methods and equations papers share, and, for what is chosen,
// its connections with the quotes they stand on and the model's sentence on why.

import type { Edge, EdgeKind, LibraryMap, MapMark, Paper } from "@quodpaper/bindings";
import { BusError } from "@quodpaper/bindings";
import { AS_TEXT, Button, Icon, IconButton, Segmented, kept, oneOf, t } from "@quodpaper/kit";
import { For, type JSX, Show, createEffect, createMemo, createResource, createSignal, on, onCleanup, onMount, untrack } from "solid-js";

import { bus, onBusEvent } from "../host";
import { EnhancingCard } from "./Enhancing";
import { type Mode, createGraphView, halo, isDark, legendRect } from "./graph-view";
import { type Level, type ShownMap, type Topic, type TopicAt, levelShown, levelsOf, mapAt, reopened, topicAt } from "./levels";
import { pick, toSegment } from "./scene";
import { RefusedList, SharedList, sharedBrief, whyNoSentence } from "./Shared";
import { project } from "../library";
import { explain, kindLabel, strength } from "./state";
import { FITTED, type Pt, drawOrder, hull, inShape, keptChoice, nameSides, placeLabels, shortTitle, strongEdges, telling } from "./view2d";
import { failureOf, needsModel } from "../shell/engine-call";
import { canExplain } from "../assistant/explain";
import { NoModel, why } from "../shell/NoModel";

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

type Picked = { kind: "paper"; index: number } | { kind: "edge"; index: number } | { kind: "mark"; index: number } | { kind: "field"; index: number } | null;
type Links = "strong" | "all";

const MODE = kept<Mode>("ep.map-mode", "flat", oneOf(["flat", "depth"]), AS_TEXT);
const LEVEL = kept<Level>("ep.map-level", "broad", oneOf(["broad", "medium", "detailed"]), AS_TEXT);
const LINKS = kept<Links>("ep.map-links", "strong", oneOf(["strong", "all"]), AS_TEXT);

/** "1 paper" or "3 papers". */
const count = (n: number, one: "map.n_papers_one" | "map.n_topics_one" | "map.n_links_one", many: "map.n_papers" | "map.n_topics" | "map.n_links"): string => (n === 1 ? t(one) : t(many, { n }));

export function MapView(props: { ids: string[]; all?: boolean; scope: string; onOpen: (p: Paper) => void }): JSX.Element {
  const [version, setVersion] = createSignal(0);
  // No papers named is the whole library (a map of nothing is never drawn).
  const [made, { refetch }] = createResource(
    // A map kept open is on the screen before the library is open: it is asked for after that.
    () => (project() ? ([props.ids, props.all === true || props.ids.length === 0, version()] as const) : null),
    ([papers, all]) => bus("connections.map", all ? {} : { papers }),
  );
  // The last map that was made stays while a new one is made, and when that fails.
  const whole = createMemo<LibraryMap | undefined>((last) => (made.error ? last : (made.latest ?? last)));
  // The topics shown: those of the level chosen, and of one that is opened, its parts.
  const [level, setLevelSignal] = createSignal<Level>(LEVEL.read());
  const [opened, setOpened] = createSignal<readonly TopicAt[]>([]);
  const map = createMemo<ShownMap | undefined>(() => {
    const m = whole();
    return m && mapAt(m, levelShown(m, level()), opened());
  });
  /** The topic opened last: the pane tells of it while its parts are shown. */
  const openTopic = createMemo((): Topic | null => {
    const m = whole();
    const at = opened().at(-1);
    return m && at ? topicAt(m, at) : null;
  });
  // Every paper of the library, for titles and opening (the map may outlive the list shown).
  const [library] = createResource(project, () =>
    bus("workspace.list_papers", { limit: 1000, offset: 0, query: null, collection: null, unfiled: false, tag: null, sort: "added" }),
  );
  const byId = createMemo(() => new Map((library() ?? []).map((p) => [p.id, p])));
  const title = (id: string): string => {
    const p = byId().get(id);
    return p?.title ?? p?.original_name ?? id.slice(0, 8);
  };
  const short = (id: string, max = 40): string => shortTitle(title(id), max);
  const open = (id: string): void => {
    const p = byId().get(id);
    if (p) props.onOpen(p);
  };
  const [reading, setReading] = createSignal(false);
  const [readFailed, setReadFailed] = createSignal("");
  const [progress, setProgress] = createSignal<{ done: number; total: number } | null>(null);
  /** Papers that belong on this map and are not on it. */
  const missing = createMemo((): string[] => {
    const m = map();
    if (!m) return [];
    if (props.all !== true && props.ids.length > 0) return m.not_profiled;
    const on = new Set(m.papers.map((p) => p.paper));
    return (library() ?? []).map((p) => p.id).filter((id) => !on.has(id));
  });
  const readMissing = async (): Promise<void> => {
    setReading(true);
    setProgress(null);
    setReadFailed("");
    try {
      await bus("connections.profile_library", { papers: missing(), force: false });
    } catch (e) {
      setReadFailed(why(failureOf(e)));
    } finally {
      setReading(false);
    }
  };

  // What the map lacks is read by itself, once for each paper (one without text stays out), and the
  // map fills up as the engine makes the links again.
  const tried = new Set<string>();
  createEffect(() => {
    if (reading() || !missing().some((id) => !tried.has(id))) return;
    for (const id of missing()) tried.add(id);
    void readMissing();
  });
  onMount(async () => {
    const off = await onBusEvent("connections.", (e) => {
      if (e.kind === "connections.changed" || e.kind === "connections.named") setVersion((v) => v + 1);
      else if (e.kind === "connections.profiling" && reading()) setProgress(e.data as { done: number; total: number });
    });
    onCleanup(off);
  });
  const readingNote = (): string => {
    const p = progress();
    return p ? t("map.reading", { n: p.done, m: p.total }) : t("connections.finding");
  };

  const [mode, setModeSignal] = createSignal<Mode>(MODE.read());
  const setMode = (m: Mode): void => {
    setModeSignal(m);
    MODE.write(m);
  };
  const [links, setLinksSignal] = createSignal<Links>(LINKS.read());
  const setLinks = (l: Links): void => {
    setLinksSignal(l);
    LINKS.write(l);
  };
  const [hidden, setHidden] = createSignal<ReadonlySet<EdgeKind>>(new Set());
  const [query, setQuery] = createSignal("");
  const kinds = createMemo(() => [...new Set((map()?.edges ?? []).map((e) => e.kind))]);
  const index = createMemo(() => new Map((map()?.papers ?? []).map((p, i) => [p.paper, i])));
  const degree = createMemo(() => {
    const d = new Map<string, number>();
    for (const e of map()?.edges ?? []) {
      d.set(e.a, (d.get(e.a) ?? 0) + 1);
      d.set(e.b, (d.get(e.b) ?? 0) + 1);
    }
    return d;
  });
  const strong = createMemo(() => strongEdges(map()?.edges ?? []));
  const order = createMemo(() => drawOrder(map()?.edges ?? []));
  const matches = createMemo((): ReadonlySet<number> => {
    const q = query().trim().toLowerCase();
    if (q.length < 2) return new Set();
    return new Set((map()?.papers ?? []).flatMap((p, i) => (title(p.paper).toLowerCase().includes(q) ? [i] : [])));
  });
  // The canvas: its size, views, pointer and keys (`graph-view.ts`).
  const graph = createGraphView<NonNullable<Picked>>({
    mode,
    spots: () => map()?.papers ?? null,
    pad: 70,
    initial: { w: 800, h: 600 },
    under: (x, y) => under(x, y),
    draw: (ctx, f) => draw(ctx, f),
    watch: () => {
      map();
      library();
      hidden();
      links();
      matches();
    },
    pickAt: (index) => ({ kind: "paper", index }),
    // A click on a topic's shape is a click on the topic.
    onPick: (p, at) => setPicked(p ?? (at ? topicUnder(at) : null)),
    onEscape: () => back(),
  });
  const { hover, picked, focusIndex } = graph;
  /** Choose a thing. A topic with parts is opened: its parts take its place. */
  const setPicked = (p: Picked): void => {
    const f = p?.kind === "field" ? map()?.fields[p.index] : undefined;
    if (f?.parts) {
      setOpened((o) => [...o, f.at]);
      graph.setHover(null);
      graph.setPicked(null);
    } else graph.setPicked(p);
  };
  /** One step back: from what is chosen, then from the topic opened last. */
  const back = (): void => {
    if (!picked()) setOpened((o) => o.slice(0, -1));
    graph.setHover(null);
    graph.setPicked(null);
  };
  const setLevel = (l: Level): void => {
    // A topic is another one at another level; what else is chosen stays.
    if (picked()?.kind === "field") graph.setPicked(null);
    graph.setHover(null);
    setOpened([]);
    setLevelSignal(l);
    LEVEL.write(l);
  };
  const levels = createMemo(() => {
    const m = whole();
    return m ? levelsOf(m) : [];
  });
  /** The paper the drawing is about: picked, else under the pointer. */
  const focusPaper = (): number | null => {
    const s = picked() ?? hover();
    return s?.kind === "paper" ? s.index : null;
  };
  /** Papers lit by what is chosen: a paper and its neighbours, an edge's two, a mark's, a topic's. */
  const lit = createMemo((): ReadonlySet<number> | null => {
    const m = map();
    const s = picked() ?? hover();
    if (!m) return null;
    if (!s) return matches().size ? matches() : openTopic() ? new Set(openTopic()?.papers) : null;
    if (s.kind === "paper") {
      const id = m.papers[s.index]?.paper;
      const out = new Set([s.index]);
      for (const e of m.edges) {
        if (hidden().has(e.kind)) continue;
        if (e.a === id) out.add(index().get(e.b) ?? -1);
        if (e.b === id) out.add(index().get(e.a) ?? -1);
      }
      return out;
    }
    if (s.kind === "edge") {
      const e = m.edges[s.index];
      return new Set(e ? [index().get(e.a) ?? -1, index().get(e.b) ?? -1] : []);
    }
    if (s.kind === "mark") return new Set(m.marks[s.index]?.uses.map((u) => u.paper) ?? []);
    return new Set(m.fields[s.index]?.papers ?? []);
  });

  let box!: HTMLElement;
  let legend: HTMLDivElement | undefined;
  let hits: { id: string; x: number; y: number; r: number; z: number }[] = [];
  /** The shapes of the topics as drawn. */
  let areas: { index: number; ring: Pt[]; pad: number }[] = [];
  let segments: { index: number; a: Pt; b: Pt }[] = [];
  const regions = document.createElement("canvas");

  const colours = (): { fg: string; muted: string; bg: string; accent: string; dark: boolean } => {
    const s = getComputedStyle(box);
    const bg = s.getPropertyValue("--bg-sunken").trim() || "#fff";
    return { fg: s.getPropertyValue("--fg").trim() || "#222", muted: s.getPropertyValue("--fg-muted").trim() || "#777", bg, accent: s.getPropertyValue("--accent").trim() || "#4f8cf7", dark: isDark(s.getPropertyValue("--bg").trim()) };
  };
  const draw = (ctx: CanvasRenderingContext2D, { w, h, dpr }: { w: number; h: number; dpr: number }): void => {
    const m = map();
    if (!m) return;
    const canvas = graph.canvas();
    const c = colours();
    const pts = graph.places(m.papers);
    const on = lit();
    const fp = focusPaper();
    const sel = picked() ?? hover();
    const depth = mode() === "depth";
    const fade = (z: number): number => (depth ? Math.max(0.4, Math.min(1, 0.7 + z * 0.35)) : 1);

    // A topic beside the one opened stands back.
    const within = openTopic();
    const parts = new Set(within?.papers);
    const aside = (f: Topic): boolean => !!within && !f.papers.some((i) => parts.has(i));

    // Topics: each a soft shape around its papers, drawn once and laid over at low strength.
    if (regions.width !== canvas.width || regions.height !== canvas.height) {
      regions.width = canvas.width;
      regions.height = canvas.height;
    }
    const rctx = regions.getContext("2d");
    const pad = depth ? 26 : 30;
    areas = [];
    if (rctx) {
      rctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      rctx.clearRect(0, 0, w, h);
      m.fields.forEach((f, fi) => {
        const ring = hull(f.papers.map((i) => pts[i]).filter((p): p is (typeof pts)[number] => !!p));
        if (!ring.length) return;
        areas.push({ index: fi, ring, pad });
        const chosen = sel?.kind === "field" && sel.index === fi;
        rctx.fillStyle = rctx.strokeStyle = `hsl(${f.hue}, ${c.dark ? 55 : 70}%, ${(c.dark ? 45 : 60) + f.tone * 8}%)`;
        rctx.globalAlpha = chosen ? 1 : sel?.kind === "field" || aside(f) ? 0.45 : 0.8;
        rctx.lineJoin = "round";
        rctx.lineCap = "round";
        rctx.lineWidth = pad * 2;
        rctx.beginPath();
        ring.forEach((p, k) => (k ? rctx.lineTo(p.x, p.y) : rctx.moveTo(p.x, p.y)));
        rctx.closePath();
        rctx.fill();
        rctx.stroke();
      });
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalAlpha = c.dark ? 0.2 : 0.16;
      ctx.drawImage(regions, 0, 0);
      ctx.restore();
    }

    // Edges: the strongest, or all; every edge of the paper pointed at, and the edge chosen.
    segments = [];
    order().forEach((i) => {
      const e = m.edges[i];
      if (!e || hidden().has(e.kind)) return;
      const ia = index().get(e.a) ?? -1;
      const ib = index().get(e.b) ?? -1;
      const a = pts[ia];
      const b = pts[ib];
      if (!a || !b) return;
      const mine = fp !== null && (ia === fp || ib === fp);
      const chosen = sel?.kind === "edge" && sel.index === i;
      const base = links() === "all" || strong().has(i);
      if (!base && !mine && !chosen) return;
      const quiet = (fp !== null && !mine) || (sel?.kind === "edge" && !chosen) || sel?.kind === "field" || sel?.kind === "mark" || (!sel && !!within && !(parts.has(ia) && parts.has(ib)));
      ctx.strokeStyle = KIND_COLOUR[e.kind];
      ctx.globalAlpha = (mine || chosen ? 0.95 : quiet ? 0.1 : (0.25 + 0.5 * e.confidence) * (telling(e) ? 1 : 0.4)) * fade((a.z + b.z) / 2);
      ctx.lineWidth = mine || chosen ? 1.5 + 2 * e.confidence : 0.8 + 1.8 * e.confidence;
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

    // A shared method or equation, when chosen: a diamond among its papers, dotted to each.
    hits = [];
    const markOn = sel?.kind === "mark" ? m.marks[sel.index] : undefined;
    if (markOn) {
      const ps = markOn.uses.map((u) => pts[u.paper]).filter((p): p is (typeof pts)[number] => !!p);
      const cx = ps.reduce((s, p) => s + p.x, 0) / Math.max(1, ps.length);
      const cy = ps.reduce((s, p) => s + p.y, 0) / Math.max(1, ps.length) - 18;
      ctx.setLineDash([2, 4]);
      ctx.strokeStyle = c.fg;
      ctx.globalAlpha = 0.6;
      ctx.lineWidth = 1.2;
      for (const p of ps) {
        ctx.beginPath();
        ctx.moveTo(cx, cy);
        ctx.lineTo(p.x, p.y);
        ctx.stroke();
      }
      ctx.setLineDash([]);
      ctx.globalAlpha = 1;
      const s = 8;
      ctx.fillStyle = markOn.kind === "equation" ? KIND_COLOUR.same_equation : KIND_COLOUR.same_method;
      ctx.beginPath();
      ctx.moveTo(cx, cy - s);
      ctx.lineTo(cx + s, cy);
      ctx.lineTo(cx, cy + s);
      ctx.lineTo(cx - s, cy);
      ctx.closePath();
      ctx.fill();
      ctx.strokeStyle = c.bg;
      ctx.lineWidth = 2;
      ctx.stroke();
    }

    // Papers: coloured by topic, sized a little by their connections; what is not chosen fades.
    const nearest = pts.map((q, i) => ({ q, i })).sort((x, y) => x.q.z - y.q.z);
    const dots: { x: number; y: number; r: number }[] = [];
    for (const { q, i } of nearest) {
      const p = m.papers[i];
      if (!p) continue;
      const deg = degree().get(p.paper) ?? 0;
      const rad = (5 + Math.min(4, deg * 0.5)) * (depth ? q.scale : 1);
      const field = m.fields[p.field ?? -1];
      const isOn = (picked()?.kind === "paper" && picked()?.index === i) || (hover()?.kind === "paper" && hover()?.index === i) || (focusIndex() === i && graph.focused());
      const dim = on !== null && !on.has(i);
      hits.push({ id: `p${i}`, x: q.x, y: q.y, r: rad, z: q.z });
      dots.push({ x: q.x, y: q.y, r: rad + 2 });
      ctx.globalAlpha = (dim ? 0.3 : 1) * fade(q.z);
      ctx.fillStyle = field ? `hsl(${field.hue}, ${c.dark ? 60 : 65}%, ${(c.dark ? 58 : 48) + field.tone * 10}%)` : c.dark ? "hsl(220, 8%, 55%)" : "hsl(220, 8%, 62%)";
      ctx.beginPath();
      ctx.arc(q.x, q.y, rad, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = c.bg;
      ctx.lineWidth = 1.5;
      ctx.stroke();
      if (isOn || matches().has(i)) {
        ctx.strokeStyle = c.accent;
        ctx.lineWidth = 2.5;
        ctx.beginPath();
        ctx.arc(q.x, q.y, rad + 2.5, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
    }

    // Names: topics first, then the papers most wanted, each only where it covers nothing.
    const blocked = legend ? [legendRect(legend, canvas)] : [];
    ctx.font = "600 12.5px system-ui, sans-serif";
    // Many names are shorter, the largest topics' first, and one with no room is left out.
    const many = m.fields.length > 12;
    const bySize = m.fields.map((f, fi) => ({ f, fi })).sort((a, b) => Number(aside(a.f)) - Number(aside(b.f)) || b.f.papers.length - a.f.papers.length);
    const topicWishes = bySize.map(({ f, fi }) => {
      const ps = f.papers.map((i) => pts[i]).filter((p): p is (typeof pts)[number] => !!p);
      const top = Math.min(...ps.map((p) => p.y));
      const cx = ps.reduce((s, p) => s + p.x, 0) / Math.max(1, ps.length);
      const text = shortTitle(f.name, many ? 30 : 48);
      return { id: `f${fi}`, text, x: cx, y: top - pad + 6, r: 0, w: ctx.measureText(text).width, h: 16, must: !depth && !many, above: true };
    });
    const placedTopics = placeLabels(topicWishes, dots, w, h, blocked);
    ctx.font = "500 11.5px system-ui, sans-serif";
    const rank = (i: number): number => {
      const isPicked = picked()?.kind === "paper" && picked()?.index === i;
      const isHover = hover()?.kind === "paper" && hover()?.index === i;
      return (isPicked ? 1000 : 0) + (isHover ? 900 : 0) + (on?.has(i) ? 500 : 0) + (matches().has(i) ? 400 : 0) + (degree().get(m.papers[i]?.paper ?? "") ?? 0);
    };
    const wantOrder = m.papers.map((p, i) => ({ p, i })).sort((x, y) => rank(y.i) - rank(x.i));
    const paperWishes = wantOrder
      .filter(({ i }) => on === null || on.has(i) || m.papers.length <= 40)
      .map(({ p, i }) => {
        const q = pts[i] as (typeof pts)[number];
        const text = short(p.paper, on?.has(i) && on.size <= 8 ? 56 : 34);
        const must = (picked()?.kind === "paper" && picked()?.index === i) || (hover()?.kind === "paper" && hover()?.index === i);
        return { id: `p${i}`, text, x: q.x, y: q.y, r: 7, w: ctx.measureText(text).width, h: 14, must };
      });
    const firstPass = placeLabels(paperWishes, dots, w, h, [...blocked, ...placedTopics]);
    // A name with no room at its length gets a second try, shorter.
    const got = new Set(firstPass.map((l) => l.id));
    const shorter = paperWishes
      .filter((l) => !got.has(l.id) && l.text.length > 24)
      .map((l) => {
        const text = short(m.papers[Number(l.id.slice(1))]?.paper ?? "", 22);
        return { ...l, text, w: ctx.measureText(text).width };
      });
    const placedPapers = [...firstPass, ...placeLabels(shorter, dots, w, h, [...blocked, ...placedTopics, ...firstPass])];
    const texts = new Map([...topicWishes, ...paperWishes, ...shorter].map((l) => [l.id, l.text]));
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    for (const l of placedPapers) {
      const i = Number(l.id.slice(1));
      const dim = on !== null && !on.has(i);
      const strongOne = (picked()?.kind === "paper" && picked()?.index === i) || (hover()?.kind === "paper" && hover()?.index === i);
      ctx.font = `${strongOne ? 650 : 500} 11.5px system-ui, sans-serif`;
      ctx.fillStyle = c.fg;
      ctx.globalAlpha = dim ? 0.35 : strongOne ? 1 : 0.85;
      halo(ctx, c.bg, texts.get(l.id) ?? "", l.x, l.y + 1);
    }
    ctx.font = "650 12.5px system-ui, sans-serif";
    for (const l of placedTopics) {
      const fi = Number(l.id.slice(1));
      const f = m.fields[fi];
      if (!f) continue;
      ctx.fillStyle = `hsl(${f.hue}, ${c.dark ? 65 : 60}%, ${c.dark ? 72 : 36}%)`;
      ctx.globalAlpha = (sel?.kind === "field" && sel.index !== fi) || aside(f) ? 0.45 : 1;
      halo(ctx, c.bg, texts.get(l.id) ?? "", l.x, l.y + 1);
      hits.push({ id: l.id, x: l.x + l.w / 2, y: l.y + l.h / 2, r: Math.max(l.w, l.h) / 2, z: -1 });
    }
    ctx.globalAlpha = 1;
    ctx.textBaseline = "alphabetic";
  };

  // A new map starts fitted, with nothing chosen. The same papers with more of them read keep the
  // view and the choice.
  let last: { ids: string; whole: LibraryMap; shown: ShownMap } | null = null;
  createEffect(
    on(whole, (w) => {
      const ids = props.ids.join(" ");
      if (w && last && last.ids === ids && last.whole.papers.length > 0) {
        const was = last.shown;
        // The topics opened are found again by their papers, or closed.
        const path = opened();
        const again = path.map((at) => reopened(last?.whole ?? w, w, at));
        const lost = again.findIndex((at) => at === null);
        setOpened((lost < 0 ? again : again.slice(0, lost)).filter((at): at is TopicAt => at !== null));
        const now = untrack(map);
        if (now) graph.setPicked((p) => p && keptChoice(was, now, p));
      } else {
        graph.setView(FITTED);
        setOpened([]);
        graph.setPicked(null);
      }
      const shown = untrack(map);
      last = w && shown ? { ids, whole: w, shown } : null;
    }),
  );
  createEffect(() => {
    const shown = map();
    if (last && shown) last.shown = shown;
  });

  const under = (x: number, y: number): Picked => {
    const id = pick(x, y, hits);
    if (id) {
      const n = Number(id.slice(1));
      return id.startsWith("p") ? { kind: "paper", index: n } : { kind: "field", index: n };
    }
    let best: { d: number; index: number } | null = null;
    for (const s of segments) {
      const d = toSegment(x, y, s.a, s.b);
      if (d < 5 && (!best || d < best.d)) best = { d, index: s.index };
    }
    return best ? { kind: "edge", index: best.index } : null;
  };
  /** The topic whose shape is at a point; the smallest, when they overlap. */
  const topicUnder = (at: Pt): Picked => {
    const size = (i: number): number => map()?.fields[i]?.papers.length ?? 0;
    const index = areas.filter((a) => inShape(at, a.ring, a.pad)).sort((a, b) => size(a.index) - size(b.index))[0]?.index;
    return index === undefined ? null : { kind: "field", index };
  };
  const toggleKind = (k: EdgeKind): void => {
    setHidden((h) => (h.has(k) ? new Set([...h].filter((x) => x !== k)) : new Set([...h, k])));
  };
  const findKeys = (e: KeyboardEvent): void => {
    if (e.key === "Enter") {
      const first = [...matches()][0];
      if (first !== undefined) setPicked({ kind: "paper", index: first });
    } else if (e.key === "Escape") setQuery("");
  };
  const hoverText = (): string => {
    const m = map();
    const s = hover();
    if (!m || !s || graph.dragging()) return "";
    if (s.kind === "paper") return title(m.papers[s.index]?.paper ?? "");
    if (s.kind === "field") return t("map.topic_of", { name: m.fields[s.index]?.name ?? "", n: m.fields[s.index]?.papers.length ?? 0 });
    if (s.kind === "mark") return m.marks[s.index]?.names.join(" · ") ?? "";
    // A link has a card of its own: what kind it is and what it stands on.
    return "";
  };
  const hoverEdge = (): Edge | null => {
    const s = hover();
    return s?.kind === "edge" && !graph.dragging() ? (map()?.edges[s.index] ?? null) : null;
  };
  const summary = (): string => {
    const m = map();
    if (!m) return props.scope;
    // No topics is said in the pane, not here.
    const topics = m.fields.length ? [count(m.fields.length, "map.n_topics_one", "map.n_topics")] : [];
    const anew = made.loading ? [t("map.making_again")] : [];
    return [props.scope, count(m.papers.length, "map.n_papers_one", "map.n_papers"), count(m.edges.length, "map.n_links_one", "map.n_links"), ...topics, ...anew].join(" · ");
  };

  /** Where the way back from the topic opened last leads. */
  const backTo = (): string => {
    const m = whole();
    const above = opened().at(-2);
    return (m && above && topicAt(m, above)?.name) || t("map.overview");
  };

  return (
    <section class="map-view" aria-label={t("map.title")} ref={box}>
      <header class="map-head">
        <div class="map-title">
          <h2>{t("map.title")}</h2>
          <span class="muted small">{summary()}</span>
        </div>
        <div class="map-tools">
          <input class="ep-input map-find" type="search" placeholder={t("map.find")} aria-label={t("map.find")} value={query()} onInput={(e) => setQuery(e.currentTarget.value)} onKeyDown={findKeys} />
          <Show when={query().trim().length >= 2}>
            <span class="muted small" aria-live="polite">
              {t("map.found", { n: matches().size })}
            </span>
          </Show>
          <Show when={levels().length > 1}>
            <Segmented label={t("map.level")} value={levels()[levelShown(whole() as LibraryMap, level())] ?? "broad"} onChange={setLevel} options={levels().map((l) => ({ value: l, label: t(`map.level_${l}`) }))} />
          </Show>
          <Segmented label={t("map.links")} value={links()} onChange={setLinks} options={[{ value: "strong", label: t("map.links_strong") }, { value: "all", label: t("map.links_all") }]} />
          <Segmented label={t("map.view")} value={mode()} onChange={setMode} options={[{ value: "flat", label: t("map.flat") }, { value: "depth", label: t("map.depth") }]} />
          <Show when={reading()}>
            <span class="muted small" role="status">
              {readingNote()}
            </span>
          </Show>
          <Show when={!reading() && missing().length > 0}>
            <Button icon="network" onClick={() => void readMissing()}>
              {missing().length === 1 ? t("map.read_missing_one") : t("map.read_missing", { n: missing().length })}
            </Button>
          </Show>
        </div>
      </header>
      <div class="map-body">
        <div class="map-stage">
          <Show when={made.loading && !map()}>
            <p class="muted map-empty map-making" role="status">{t("map.making")}</p>
          </Show>
          <Show when={!made.loading && made.error}>
            <div class="map-empty map-failed" classList={{ "map-progress-over": !!map() }} role="alert">
              <p class="error">{made.error instanceof BusError ? made.error.message : String(made.error)}</p>
              <Button onClick={() => void refetch()}>{t("map.try_again")}</Button>
            </div>
          </Show>
          <Show when={readFailed()}>
            <p class="error map-empty" role="alert">{readFailed()}</p>
          </Show>
          <Show when={map() && map()?.papers.length === 0}>
            <p class="muted map-empty">{reading() ? readingNote() : t("map.empty")}</p>
          </Show>
          <canvas
            ref={graph.ref}
            class="map-canvas"
            tabIndex={0}
            aria-label={mode() === "flat" ? t("map.canvas_label") : t("map.canvas_label_3d")}
            {...graph.events}
          />
          <Show when={hoverText()}>
            <div class="map-hover-text">{hoverText()}</div>
          </Show>
          <Show when={hoverEdge()}>
            {(e) => (
              <div class="map-hover-card" role="status">
                <div class="map-hover-head" style={{ color: KIND_COLOUR[e().kind] }}>
                  <span class="map-swatch" classList={{ dashed: e().kind === "related" }} style={{ background: KIND_COLOUR[e().kind] }} />
                  {kindLabel(e().kind)} · {strength(e().confidence)}
                </div>
                <div class="map-hover-pair muted small">
                  {short(e().a, 40)} ↔ {short(e().b, 40)}
                </div>
                <SharedList shared={e().shared} most={5} />
                <Show when={!e().shared?.length}>
                  <span class="muted small">{t("connections.shared.none")}</span>
                </Show>
              </div>
            )}
          </Show>
          <div class="map-zoom">
            <IconButton icon="zoom-in" size="sm" label={t("map.zoom_in")} onClick={() => graph.zoomBy(1.3)} />
            <IconButton icon="zoom-out" size="sm" label={t("map.zoom_out")} onClick={() => graph.zoomBy(1 / 1.3)} />
            <button type="button" class="map-fit" onClick={graph.fitView}>
              {t("map.fit")}
            </button>
          </div>
          <div class="map-legend" aria-label={t("map.legend")} ref={legend}>
            <For each={kinds()}>
              {(k) => (
                <button type="button" class="map-legend-item" aria-pressed={!hidden().has(k)} onClick={() => toggleKind(k)}>
                  <span class="map-swatch" classList={{ dashed: k === "related" }} style={{ background: KIND_COLOUR[k] }} />
                  {kindLabel(k)}
                </button>
              )}
            </For>
          </div>
        </div>
        <aside class="map-pane" aria-label={t("map.details")} aria-live="polite">
          <Show when={map()}>
            {(m) => (
              <Show
                when={picked()}
                keyed
                fallback={
                  <Show when={openTopic()} keyed fallback={<Overview map={m()} short={short} onPick={setPicked} />}>
                    {(f) => (
                      <div class="map-pane-body">
                        <BackButton label={backTo()} onClick={back} />
                        <FieldPane field={f} map={m()} short={short} onPick={setPicked} />
                      </div>
                    )}
                  </Show>
                }
              >
                {(p) => (
                  <div class="map-pane-body">
                    <BackButton label={openTopic()?.name ?? t("map.overview")} onClick={back} />
                    <Show when={p.kind === "paper"}>
                      <PaperPane index={p.index} map={m()} title={title} short={short} onPick={setPicked} onOpen={open} />
                    </Show>
                    <Show when={p.kind === "edge" && m().edges[p.index]}>
                      {(e) => <EdgePane edge={e()} short={short} title={title} onPick={setPicked} index={index()} onOpen={open} />}
                    </Show>
                    <Show when={p.kind === "mark" && m().marks[p.index]}>
                      {(k) => <MarkPane mark={k()} map={m()} short={short} onPick={setPicked} onOpen={open} />}
                    </Show>
                    <Show when={p.kind === "field" && m().fields[p.index]}>
                      {(f) => <FieldPane field={f()} map={m()} short={short} onPick={setPicked} />}
                    </Show>
                  </div>
                )}
              </Show>
            )}
          </Show>
        </aside>
      </div>
      {/* The same map as a list, for a screen reader. */}
      <ul class="sr-only">
        <For each={map()?.papers ?? []}>
          {(p) => (
            <li>
              {title(p.paper)}
              {p.field !== undefined && p.field !== null ? ` (${map()?.fields[p.field]?.name ?? ""})` : ""}:{" "}
              {(map()?.edges ?? [])
                .filter((e) => e.a === p.paper || e.b === p.paper)
                .map((e) => `${kindLabel(e.kind)} ${title(e.a === p.paper ? e.b : e.a)}${sharedBrief(e.shared) ? ` (${sharedBrief(e.shared)})` : ""}`)
                .join("; ")}
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}

/** What a topic is named by, in words. */
function namedBy(by: string): string {
  if (by === "method") return t("map.named_method");
  if (by === "equation") return t("map.named_equation");
  if (by === "title") return t("map.named_title");
  if (by === "model") return t("map.named_model");
  return t("map.named_terms");
}

/** The colour of a topic; grey for papers in none. */
function Swatch(props: { of: Topic | null | undefined }): JSX.Element {
  return <span class="map-swatch round" style={{ background: props.of ? `hsl(${props.of.hue}, 65%, ${50 + props.of.tone * 10}%)` : "var(--fg-muted)" }} />;
}

/** The way back, with the keyboard on it when it was on what the pane showed before. */
function BackButton(props: { label: string; onClick: () => void }): JSX.Element {
  let button!: HTMLButtonElement;
  onMount(() => {
    if (document.activeElement === document.body) button.focus({ preventScroll: true });
  });
  return (
    <button type="button" class="map-back" ref={button} onClick={() => props.onClick()}>
      <Icon name="arrow-left" size={14} />
      {props.label}
    </button>
  );
}

/** The pane with nothing chosen: the topics with their papers, and what papers share. */
function Overview(props: { map: ShownMap; short: (id: string, max?: number) => string; onPick: (p: Picked) => void }): JSX.Element {
  const loose = (): number[] => props.map.papers.flatMap((p, i) => (p.field === undefined || p.field === null ? [i] : []));
  const topicsOf = (k: MapMark): number => new Set(k.uses.map((u) => props.map.papers[u.paper]?.field ?? `p${u.paper}`)).size;
  return (
    <div class="map-pane-body">
      <p class="muted small map-hint">{t("map.hint")}</p>
      <Show when={(props.map.proven ?? 0) + (props.map.enhanced ?? 0) + (props.map.edited ?? 0) + (props.map.confirmed ?? 0) + (props.map.left_out ?? 0) > 0}>
        <p class="muted small map-equations">{t("map.equations", { proven: props.map.proven ?? 0, enhanced: props.map.enhanced ?? 0, edited: props.map.edited ?? 0, confirmed: props.map.confirmed ?? 0, left: props.map.left_out ?? 0 })}</p>
      </Show>
      <EnhancingCard />
      <h3 class="map-pane-head">{t("map.topics")}</h3>
      <Show when={props.map.fields.length} fallback={<p class="muted small">{t("map.topics_none")}</p>}>
        <ul class="map-topics">
          <For each={props.map.fields}>
            {(f, fi) => (
              <li>
                <button type="button" class="map-topic" onClick={() => props.onPick({ kind: "field", index: fi() })}>
                  <Swatch of={f} />
                  <span class="map-topic-name">{f.name}</span>
                  <span class="muted small">{f.papers.length}</span>
                </button>
                <ul class="map-topic-papers">
                  <For each={f.papers}>
                    {(i) => (
                      <li>
                        <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "paper", index: i })}>
                          {props.short(props.map.papers[i]?.paper ?? "", 60)}
                        </button>
                      </li>
                    )}
                  </For>
                </ul>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={loose().length}>
        <h4 class="map-pane-sub">{t("map.loose")}</h4>
        <ul class="map-topic-papers">
          <For each={loose()}>
            {(i) => (
              <li>
                <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "paper", index: i })}>
                  {props.short(props.map.papers[i]?.paper ?? "", 60)}
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <h3 class="map-pane-head">{t("map.shared")}</h3>
      <Show when={props.map.marks.length} fallback={<p class="muted small">{t("map.shared_none")}</p>}>
        <ul class="map-box-list">
          <For each={props.map.marks}>
            {(k, ki) => (
              <li>
                <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "mark", index: ki() })}>
                  <span class="map-diamond" style={{ background: k.kind === "equation" ? KIND_COLOUR.same_equation : KIND_COLOUR.same_method }} />
                  <span class="map-link-text">{k.name}</span>
                  <span class="muted small">{topicsOf(k) === 1 ? t("map.shared_by_one", { n: k.uses.length }) : t("map.shared_by", { n: k.uses.length, f: topicsOf(k) })}</span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </div>
  );
}

/** A connection as a row: its kind, the other paper, and the model's sentence when made. */
function EdgeRow(props: { edge: Edge; from: string; short: (id: string, max?: number) => string; onPick: () => void }): JSX.Element {
  const other = (): string => (props.edge.a === props.from ? props.edge.b : props.edge.a);
  const parts = (): { text: string; side?: "a" | "b" }[] => nameSides(props.edge.explanation ?? "", props.edge.a === props.from ? t("map.this_paper") : props.short(props.edge.a, 32), props.edge.b === props.from ? t("map.this_paper") : props.short(props.edge.b, 32));
  return (
    <li class="map-edge-row">
      <button type="button" class="map-box-link" onClick={() => props.onPick()}>
        <span class="map-swatch" classList={{ dashed: props.edge.kind === "related" }} style={{ background: KIND_COLOUR[props.edge.kind] }} />
        <span class="map-link-text">
          <span class="map-edge-title">{props.short(other(), 70)}</span>
          <span class="muted small">
            {kindLabel(props.edge.kind)} · {strength(props.edge.confidence)}
          </span>
          <Show when={sharedBrief(props.edge.shared)}>
            <span class="small map-edge-shared">{sharedBrief(props.edge.shared)}</span>
          </Show>
          <Show when={props.edge.explanation}>
            <span class="map-edge-why small">
              <For each={parts()}>{(s) => (s.side ? <em>{s.text}</em> : s.text)}</For>
            </span>
          </Show>
        </span>
      </button>
    </li>
  );
}

function PaperPane(props: { index: number; map: ShownMap; title: (id: string) => string; short: (id: string, max?: number) => string; onPick: (p: Picked) => void; onOpen: (id: string) => void }): JSX.Element {
  const p = (): LibraryMap["papers"][number] | undefined => props.map.papers[props.index];
  const id = (): string => p()?.paper ?? "";
  const edges = (): { e: Edge; i: number }[] =>
    props.map.edges
      .map((e, i) => ({ e, i }))
      .filter(({ e }) => e.a === id() || e.b === id())
      .sort((x, y) => y.e.confidence - x.e.confidence);
  const marks = (): { k: MapMark; i: number }[] => props.map.marks.map((k, i) => ({ k, i })).filter(({ k }) => k.uses.some((u) => u.paper === props.index));
  return (
    <>
      <h3 class="map-pane-title">{props.title(id())}</h3>
      <Show when={p()?.field !== undefined && p()?.field !== null}>
        <button type="button" class="map-chip" onClick={() => props.onPick({ kind: "field", index: p()?.field ?? 0 })}>
          <Swatch of={props.map.fields[p()?.field ?? -1]} />
          {props.map.fields[p()?.field ?? 0]?.name}
        </button>
      </Show>
      <div class="connected-actions">
        <Button icon="book-open" onClick={() => props.onOpen(id())}>
          {t("connections.open")}
        </Button>
      </div>
      <h4 class="map-pane-sub">
        {t("map.connections")} <span class="muted">{edges().length}</span>
      </h4>
      <Show when={edges().length} fallback={<p class="muted small">{t("map.no_edges")}</p>}>
        <ul class="map-box-list">
          <For each={edges()}>{({ e, i }) => <EdgeRow edge={e} from={id()} short={props.short} onPick={() => props.onPick({ kind: "edge", index: i })} />}</For>
        </ul>
      </Show>
      <Show when={marks().length}>
        <h4 class="map-pane-sub">{t("map.its_shared")}</h4>
        <ul class="map-box-list">
          <For each={marks()}>
            {({ k, i }) => (
              <li>
                <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "mark", index: i })}>
                  <span class="map-diamond" style={{ background: k.kind === "equation" ? KIND_COLOUR.same_equation : KIND_COLOUR.same_method }} />
                  <span class="map-link-text">{k.name}</span>
                  <span class="muted small">{t("map.with_others", { n: k.uses.length - 1 })}</span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </>
  );
}

function EdgePane(props: { edge: Edge; title: (id: string) => string; short: (id: string, max?: number) => string; index: Map<string, number>; onPick: (p: Picked) => void; onOpen: (id: string) => void }): JSX.Element {
  // The model is asked once for each connection; the engine keeps the sentence.
  const [why, { refetch }] = createResource(
    () => props.edge.id,
    async (id) => {
      try {
        const e = await explain(id);
        return { text: e.explanation ?? whyNoSentence(e), made: !!e.explanation, failed: false, missing: false };
      } catch (err) {
        const missing = needsModel(failureOf(err).kind);
        return { text: missing ? t("map.no_model") : t("map.model_failed"), made: false, failed: true, missing };
      }
    },
  );
  // Connected meanwhile: asked again.
  createEffect(() => canExplain("links") && !why.loading && why()?.missing && void refetch());
  const a = (): string => props.short(props.edge.a, 48);
  const b = (): string => props.short(props.edge.b, 48);
  const side = (s: string, source: string): string => (s === "a" ? a() : s === "b" ? b() : source === "known" ? t("connections.quote_known") : t("connections.quote_pack"));
  return (
    <>
      <p class="map-box-kind" style={{ color: KIND_COLOUR[props.edge.kind] }}>
        <span class="map-swatch" classList={{ dashed: props.edge.kind === "related" }} style={{ background: KIND_COLOUR[props.edge.kind] }} />
        {kindLabel(props.edge.kind)} · {strength(props.edge.confidence)}
      </p>
      <ul class="map-box-list map-pair">
        <For each={[props.edge.a, props.edge.b]}>
          {(p) => (
            <li>
              <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "paper", index: props.index.get(p) ?? 0 })}>
                <Icon name="file-text" size={14} />
                <span class="map-link-text">{props.title(p)}</span>
              </button>
            </li>
          )}
        </For>
      </ul>
      <h4 class="map-pane-sub">{t("connections.shared.head")}</h4>
      <Show when={props.edge.shared?.length} fallback={<p class="muted small">{t("connections.shared.none")}</p>}>
        <SharedList shared={props.edge.shared} />
      </Show>
      <RefusedList edge={props.edge} />
      <h4 class="map-pane-sub">{t("map.why")}</h4>
      <div class="map-why">
        <Show when={!why.loading} fallback={<p class="muted">{t("connections.explaining")}</p>}>
          <p classList={{ muted: !why()?.made }}>
            <Show when={why()?.made} fallback={why()?.text}>
              <For each={nameSides(why()?.text ?? "", a(), b())}>{(s) => (s.side ? <em>{s.text}</em> : s.text)}</For>
            </Show>
          </p>
          <Show when={why()?.missing}>
            <NoModel />
          </Show>
        </Show>
      </div>
      <ul class="connected-quotes">
        <For each={props.edge.evidence ?? []}>
          {(q) => (
            <li>
              <span class="muted small">
                {side(q.side, q.source)}
                {q.page ? ` · ${t("map.page", { n: q.page })}` : ""}
                {q.enhanced ? ` · ${t("connections.enhanced")}` : ""}
                {q.edited ? ` · ${t("connections.edited")}` : ""}
                {q.confirmed ? ` · ${t("connections.confirmed")}` : ""}
              </span>
              <blockquote>{q.quote}</blockquote>
            </li>
          )}
        </For>
      </ul>
      <div class="connected-actions">
        <Button icon="book-open" onClick={() => props.onOpen(props.edge.a)}>
          {t("map.open_named", { name: props.short(props.edge.a, 22) })}
        </Button>
        <Button icon="book-open" onClick={() => props.onOpen(props.edge.b)}>
          {t("map.open_named", { name: props.short(props.edge.b, 22) })}
        </Button>
      </div>
    </>
  );
}

function MarkPane(props: { mark: MapMark; map: ShownMap; short: (id: string, max?: number) => string; onPick: (p: Picked) => void; onOpen: (id: string) => void }): JSX.Element {
  const others = (): string[] => props.mark.names.filter((n) => n !== props.mark.name);
  return (
    <>
      <p class="map-box-kind">{props.mark.kind === "equation" ? t("map.equation") : t("map.method")}</p>
      <h3 class="map-pane-title">{props.mark.name}</h3>
      <Show when={others().length}>
        <p class="small">
          <span class="muted">{t("connections.also_called")}:</span> {others().slice(0, 8).join(" · ")}
        </p>
      </Show>
      <ul class="connected-quotes">
        <For each={props.mark.uses}>
          {(u) => (
            <li>
              <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "paper", index: u.paper })}>
                <Swatch of={props.map.fields[props.map.papers[u.paper]?.field ?? -1]} />
                <span class="map-link-text">
                  <strong>{props.short(props.map.papers[u.paper]?.paper ?? "", 60)}</strong>
                  <span class="muted small"> · {t("map.page", { n: u.page })}</span>
                </span>
              </button>
              <blockquote>{u.quote}</blockquote>
            </li>
          )}
        </For>
      </ul>
    </>
  );
}

function FieldPane(props: { field: Topic; map: ShownMap; short: (id: string, max?: number) => string; onPick: (p: Picked) => void }): JSX.Element {
  const inside = createMemo((): ReadonlySet<number> => new Set(props.field.papers));
  /** Its parts, while it is opened. */
  const parts = (): { f: Topic; i: number }[] => props.map.fields.map((f, i) => ({ f, i })).filter(({ f }) => f.at.level > props.field.at.level && f.papers.every((p) => inside().has(p)));
  const at = createMemo(() => new Map(props.map.papers.map((p, i) => [p.paper, i])));
  const fieldOf = (id: string): number | null => props.map.papers[at().get(id) ?? -1]?.field ?? null;
  const within = (): { e: Edge; i: number }[] =>
    props.map.edges
      .map((e, i) => ({ e, i }))
      .filter(({ e }) => inside().has(at().get(e.a) ?? -1) && inside().has(at().get(e.b) ?? -1))
      .sort((x, y) => y.e.confidence - x.e.confidence)
      .slice(0, 6);
  const outward = (): { field: number | null; n: number }[] => {
    const n = new Map<number | null, number>();
    for (const e of props.map.edges) {
      const ia = inside().has(at().get(e.a) ?? -1);
      const ib = inside().has(at().get(e.b) ?? -1);
      if (ia === ib) continue;
      const other = fieldOf(ia ? e.b : e.a);
      n.set(other, (n.get(other) ?? 0) + 1);
    }
    return [...n].map(([field, k]) => ({ field, n: k })).sort((x, y) => y.n - x.n);
  };
  const shared = (): { k: MapMark; i: number }[] => props.map.marks.map((k, i) => ({ k, i })).filter(({ k }) => k.uses.filter((u) => inside().has(u.paper)).length >= 2);
  return (
    <>
      <p class="map-box-kind">
        <Swatch of={props.field} />
        {t("map.topic")}
      </p>
      <h3 class="map-pane-title">{props.field.name}</h3>
      <Show when={props.field.about}>
        <p>{props.field.about}</p>
      </Show>
      <p class="muted small">{namedBy(props.field.named_by)}</p>
      <Show when={parts().length}>
        <h4 class="map-pane-sub">
          {t("map.topic_parts")} <span class="muted">{parts().length}</span>
        </h4>
        <ul class="map-topics">
          <For each={parts()}>
            {({ f, i }) => (
              <li>
                <button type="button" class="map-topic" onClick={() => props.onPick({ kind: "field", index: i })}>
                  <Swatch of={f} />
                  <span class="map-topic-name">{f.name}</span>
                  <span class="muted small">{f.papers.length}</span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <h4 class="map-pane-sub">
        {t("map.topic_papers")} <span class="muted">{props.field.papers.length}</span>
      </h4>
      <ul class="map-box-list">
        <For each={props.field.papers}>
          {(i) => (
            <li>
              <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "paper", index: i })}>
                <Icon name="file-text" size={14} />
                <span class="map-link-text">{props.short(props.map.papers[i]?.paper ?? "", 70)}</span>
              </button>
            </li>
          )}
        </For>
      </ul>
      <Show when={shared().length}>
        <h4 class="map-pane-sub">{t("map.topic_shared")}</h4>
        <ul class="map-box-list">
          <For each={shared()}>
            {({ k, i }) => (
              <li>
                <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "mark", index: i })}>
                  <span class="map-diamond" style={{ background: k.kind === "equation" ? KIND_COLOUR.same_equation : KIND_COLOUR.same_method }} />
                  <span class="map-link-text">{k.name}</span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={within().length}>
        <h4 class="map-pane-sub">{t("map.topic_links")}</h4>
        <ul class="map-box-list">
          <For each={within()}>
            {({ e, i }) => (
              <li>
                <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "edge", index: i })}>
                  <span class="map-swatch" classList={{ dashed: e.kind === "related" }} style={{ background: KIND_COLOUR[e.kind] }} />
                  <span class="map-link-text">
                    {props.short(e.a, 30)} ↔ {props.short(e.b, 30)}
                    <span class="muted small"> · {kindLabel(e.kind)}</span>
                  </span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={outward().length}>
        <h4 class="map-pane-sub">{t("map.topic_out")}</h4>
        <ul class="map-box-list">
          <For each={outward()}>
            {(o) => (
              <li>
                <Show
                  when={o.field !== null}
                  fallback={
                    <span class="map-box-link static">
                      <Swatch of={null} />
                      <span class="map-link-text">{t("map.loose")}</span>
                      <span class="muted small">{o.n}</span>
                    </span>
                  }
                >
                  <button type="button" class="map-box-link" onClick={() => props.onPick({ kind: "field", index: o.field ?? 0 })}>
                    <Swatch of={props.map.fields[o.field ?? -1]} />
                    <span class="map-link-text">{props.map.fields[o.field ?? 0]?.name}</span>
                    <span class="muted small">{o.n}</span>
                  </button>
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </>
  );
}
