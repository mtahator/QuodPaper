// Draws a formula for the document engine, which compares the drawing with the page (ADR-019).
// KaTeX is loaded with the first formula. On screen only the two readings of an equation are drawn
// with it, so that the person sees what was compared.

import { bus, onBusEvent } from "../host";
import { asked, toBase64 } from "./formula-ask";

interface Katex {
  render(latex: string, to: HTMLElement, options: object): void;
  renderToString(latex: string, options: object): string;
}

const BASE = `${import.meta.env.BASE_URL}katex/`;
const OPTIONS = { displayMode: true, throwOnError: true, strict: false, trust: false, maxExpand: 200 };
/** Pixels of the picture for one of the page: like the sharpness the page is read at. */
const SCALE = 2;
/** No printed formula is larger; a runaway one would eat the memory. */
const MOST_W = 4000;
const MOST_H = 3000;

let katex: Promise<Katex> | undefined;
let faces: Map<string, string> | undefined;
const inlined = new Map<string, Promise<string>>();
let rules = "";

async function load(): Promise<Katex> {
  const css = await (await fetch(`${BASE}katex.min.css`)).text();
  faces = new Map();
  rules = css.replace(/@font-face\{[^}]*\}/g, (f) => {
    const name = `${/font-family:([^;}]*)/.exec(f)?.[1]}|${/font-weight:([^;}]*)/.exec(f)?.[1] ?? 400}|${/font-style:([^;}]*)/.exec(f)?.[1] ?? "normal"}`;
    faces?.set(name, f);
    return "";
  });
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = `${BASE}katex.min.css`;
  const script = document.createElement("script");
  script.src = `${BASE}katex.min.js`;
  const loaded = (e: HTMLElement): Promise<void> => new Promise((ok, no) => ((e.onload = () => ok()), (e.onerror = () => no(new Error("KaTeX is missing")))));
  const both = [loaded(link), loaded(script)];
  document.head.append(link, script);
  await Promise.all(both);
  return (window as unknown as { katex: Katex }).katex;
}

const ready = (): Promise<Katex> => (katex ??= load().catch((e: unknown) => ((katex = undefined), Promise.reject(e))));

/** A formula as KaTeX prints it, for the screen; fails when it cannot be drawn. */
export const formulaHtml = async (latex: string): Promise<string> => (await ready()).renderToString(latex, { ...OPTIONS, output: "html" });

/** The font rule with the font itself in it: a picture may not load anything. */
function withFont(name: string): Promise<string> {
  const face = faces?.get(name);
  if (!face) return Promise.resolve("");
  let f = inlined.get(name);
  if (!f) {
    const file = /url\(([^)]*)\)/.exec(face)?.[1] ?? "";
    f = fetch(BASE + file)
      .then((r) => r.arrayBuffer())
      .then((b) => face.replace(/url\([^)]*\)/, `url(data:font/woff2;base64,${toBase64(new Uint8Array(b))})`));
    inlined.set(name, f);
  }
  return f;
}

/** The fonts the signs of `e` are set in, as `family|weight|style`. */
function fontsOf(e: HTMLElement): string[] {
  const out = new Set<string>();
  for (const x of e.querySelectorAll<HTMLElement>(".katex-html *")) {
    if (![...x.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent)) continue;
    const s = getComputedStyle(x);
    const family = s.fontFamily.split(",")[0]?.replaceAll('"', "").trim();
    out.add(`${family}|${Number(s.fontWeight) >= 600 ? 700 : 400}|${s.fontStyle}`);
  }
  return [...out];
}

async function picture(k: Katex, latex: string): Promise<{ width: number; height: number; data: string } | null> {
  const box = document.createElement("div");
  box.style.cssText = "display:inline-block;padding:14px 10px;font-size:21px;line-height:normal;white-space:nowrap;color:#000;background:#fff;font-family:serif;text-align:left";
  const away = document.createElement("div");
  away.style.cssText = "position:fixed;left:-20000px;top:0;width:10000px;visibility:hidden;pointer-events:none;contain:layout";
  away.setAttribute("aria-hidden", "true");
  away.append(box);
  document.body.append(away);
  try {
    k.render(latex, box, OPTIONS);
    const fonts = fontsOf(box);
    await Promise.all(fonts.map((f) => {
      const [family, weight, style] = f.split("|");
      return document.fonts.load(`${style} ${weight} 21px ${family}`);
    }));
    const r = box.getBoundingClientRect();
    const [w, h] = [Math.ceil(r.width) + 2, Math.ceil(r.height) + 2];
    if (w > MOST_W || h > MOST_H) return null;
    // The hidden MathML copy is not needed in the picture.
    box.querySelectorAll(".katex-mathml").forEach((m) => m.remove());
    const css = (await Promise.all(fonts.map(withFont))).join("") + rules + ".katex-display{margin:0}";
    const style = document.createElement("style");
    style.textContent = css;
    box.prepend(style);
    const body = new XMLSerializer().serializeToString(box);
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w * SCALE}" height="${h * SCALE}" viewBox="0 0 ${w} ${h}"><foreignObject x="0" y="0" width="${w}" height="${h}">${body}</foreignObject></svg>`;
    const image = new Image();
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = w * SCALE;
    canvas.height = h * SCALE;
    const g = canvas.getContext("2d", { willReadFrequently: true });
    if (!g) throw new Error("no canvas");
    g.fillStyle = "#fff";
    g.fillRect(0, 0, canvas.width, canvas.height);
    g.drawImage(image, 0, 0);
    const p = g.getImageData(0, 0, canvas.width, canvas.height).data;
    const grey = new Uint8Array(canvas.width * canvas.height);
    for (let i = 0; i < grey.length; i++) grey[i] = ((p[4 * i] ?? 255) * 299 + (p[4 * i + 1] ?? 255) * 587 + (p[4 * i + 2] ?? 255) * 114) / 1000;
    return { width: canvas.width, height: canvas.height, data: toBase64(grey) };
  } finally {
    away.remove();
  }
}

/** The formula as MathML, and drawn when `wanted`. Nothing when the LaTeX is not right. */
export async function drawFormula(latex: string, wanted: boolean): Promise<{ mathml?: string; picture?: { width: number; height: number; data: string } }> {
  const k = await ready();
  let mathml: string;
  try {
    const s = k.renderToString(latex, { ...OPTIONS, output: "mathml" });
    mathml = /<math[\s\S]*<\/math>/.exec(s)?.[0] ?? "";
  } catch {
    return {};
  }
  if (!wanted) return { mathml };
  const p = await picture(k, latex);
  return p ? { mathml, picture: p } : {};
}

/** Answer the engine's questions from now on. */
export function drawForTheEngine(): void {
  void onBusEvent("document.draw_formula", (e) => {
    const q = asked(e.data);
    if (!q) return;
    // A drawing that fails here says nothing about the LaTeX: the engine then does not take the
    // formula as checked.
    void drawFormula(q.latex, q.picture)
      .catch((x: unknown) => (console.warn("a formula could not be drawn", x), { failed: true }))
      .then((d) => bus("document.formula_drawn", { id: q.id, ...d }))
      .catch(() => undefined);
  }).then(() => bus("document.formula_drawn", {}).catch(() => undefined));
}
