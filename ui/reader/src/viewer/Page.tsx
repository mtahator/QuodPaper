// One page: the drawing, the text layer for selection, annotations, the link layer and search
// highlights.
// Sizes come from the layout; the drawing is redone only when the zoom settles, so zoom gestures
// are CSS-scaled (no blank flash).
//
// Drawing (ADR-003, amended after measuring): PDFium draws on its own thread and the page arrives
// as a cached image the browser decodes off the main thread, so scrolling never waits for drawing.
// PDF.js draws only for the recoloured themes (dark, night, high contrast), which need its page
// colours; its drawing runs on the main thread.

import type { BlobRef, Link, PageColors, PageRect, PageText } from "@quodpaper/bindings";
import { t } from "@quodpaper/kit";
import { clean, selectionRows } from "../annotations/geometry";
import { type CharRange, selectionRanges } from "../annotations/selection";
import { For, type JSX, Show, createEffect, createSignal, onCleanup, untrack } from "solid-js";
import { unwrap } from "solid-js/store";

import { AnnotationLayer } from "../annotations/AnnotationLayer";
import { bus, renderUrl } from "../host";
import { PageLinks, RegionTool } from "../intel/PageLinks";
import { hoverLeave, hoverStay, peek, setPeek, symbolsOf } from "../intel/state";
import { HOVER_MS, looksLikeSymbol, symbolFor } from "../intel/symbol-hover";
import type { PDFDocumentProxy } from "./pdf";
import { drawnOf, keepDrawn, previewKey, previewOf } from "./previews";
import { enqueue } from "./queue";
import { fillWords } from "./words";

/** Largest drawing for one page (pixels), so high zoom does not exhaust memory. */
const MAX_PIXELS = 16_000_000;

export interface PageProps {
  /** The paper (annotations belong to it). */
  paper: string;
  file: BlobRef;
  /** The PDF.js document, loaded only when a recoloured paper needs it. */
  doc: () => Promise<PDFDocumentProxy>;
  page: number;
  width: number;
  height: number;
  /** CSS pixels per point the slot is laid out with (changes live during a zoom gesture). */
  layoutScale: number;
  /** Settled CSS pixels per point (the drawing is redone when it changes). */
  renderScale: number;
  /** Distance from the view centre, for the render queue. */
  priority: () => number;
  /** Page colours of the paper setting, or null for pages as printed. */
  colors: PageColors | null;
  text: PageText | undefined;
  links: Link[] | undefined;
  highlights: PageRect[];
  activeHighlight: PageRect | null;
  onInternalLink: (page: number, top: number | null) => void;
  onLinkHover: (target: { page: number; top: number | null } | null, at: DOMRect | null) => void;
  onExternalLink: (url: string) => void;
  /** Selected characters of this page. */
  selection: CharRange | null;
  /** Page-space y of a line to mark briefly, or null. */
  flash?: number | null;
  /** The thing to mark briefly, instead of its line. */
  marked?: PageRect | undefined;
}

function box(r: PageRect, scale: number): JSX.CSSProperties {
  return {
    left: `${r.x0 * scale}px`,
    top: `${r.y0 * scale}px`,
    width: `${(r.x1 - r.x0) * scale}px`,
    height: `${(r.y1 - r.y0) * scale}px`,
  };
}

export function Page(props: PageProps): JSX.Element {
  let host!: HTMLDivElement;
  // A recent sharp drawing shows at once; otherwise the preview does until the drawing is ready.
  const [image, setImage] = createSignal<string | null>(drawnOf(previewKey(props.file.hash, props.colors), props.page)?.url ?? null);
  const preview = (): string | undefined => previewOf(previewKey(props.file.hash, props.colors), props.page);
  let drawnIn = untrack(() => previewKey(props.file.hash, props.colors));

  createEffect(() => {
    const scale = props.renderScale;
    const colors = props.colors;
    const pageNo = props.page;
    const key = previewKey(props.file.hash, colors);
    // The page's own width: the same at every zoom (only the settled scale draws anew).
    const wanted = untrack(() => props.width / props.layoutScale) * scale * (window.devicePixelRatio || 1);
    const have = drawnOf(key, pageNo);
    if (have && have.width >= Math.min(wanted, 8192) * 0.95) {
      drawnIn = key;
      setImage(have.url);
      return;
    }
    // Other page colours: a page out of view must not come into it in the old ones.
    if (drawnIn !== key && untrack(props.priority) >= 1) setImage(have?.url ?? null);
    drawnIn = key;
    const cancel = enqueue({
      priority: props.priority,
      run: async (signal) => {
        const ratio = window.devicePixelRatio || 1;
        {
          // Width in device pixels, capped so the image stays under MAX_PIXELS.
          const aspect = props.height / Math.max(1, props.width);
          const want = (props.width / props.layoutScale) * scale * ratio;
          const width = Math.max(16, Math.round(Math.min(want, Math.sqrt(MAX_PIXELS / Math.max(0.01, aspect)), 8192)));
          // The engine draws the page in the colours of the paper, so every paper uses this fast path.
          const r = await bus("document.render", { file: props.file, page: pageNo, width_px: width, ...(colors ? { colors } : {}) });
          if (signal.aborted) return;
          const url = renderUrl(r.image.hash);
          const img = new Image();
          img.src = url;
          // Never wait forever on a decode (a blocked or broken image must not stall the queue).
          await Promise.race([img.decode().catch(() => {}), new Promise((r) => setTimeout(r, 5000))]);
          if (signal.aborted) return;
          host.querySelector("canvas.page-canvas")?.remove();
          // The engine may give a kept picture wider than asked: remember what it really is.
          keepDrawn(key, pageNo, img, r.width_px);
          setImage(url);
          return;
        }
      },
    });
    onCleanup(cancel);
  });

  return (
    <div class="page" ref={host} style={{ width: `${props.width}px`, height: `${props.height}px` }} data-page={props.page}>
      {/* The preview stays under the sharp drawing: until the browser has painted that one, no empty page is seen. */}
      <Show when={preview()}>{(src) => <img class="page-preview" src={src()} alt="" draggable={false} />}</Show>
      <Show when={image()}>{(src) => <img class="page-canvas" src={src()} alt="" draggable={false} />}</Show>
      <div class="highlight-layer">
        <For each={props.highlights}>{(r) => <div class="hit" classList={{ active: props.activeHighlight === r }} style={box(r, props.layoutScale)} />}</For>
      </div>
      <div class="selection-layer" aria-hidden="true">
        <Show when={props.selection && props.text}>
          <For each={selectionRows(props.text as PageText, props.selection?.start ?? 0, props.selection?.end ?? 0)}>
            {(r) => <div class="selection-row" style={box(r, props.layoutScale)} />}
          </For>
        </Show>
      </div>
      <TextLayer text={props.text} scale={props.layoutScale} file={props.file} priority={props.priority} />
      <Show when={props.flash !== null && props.flash !== undefined}>
        <Show when={props.marked} fallback={<div class="flash-band" style={{ top: `${(props.flash ?? 0) * props.layoutScale - 4}px`, height: `${18 * props.layoutScale}px` }} />}>
          {(r) => <div class="flash-box" style={box(r(), props.layoutScale)} />}
        </Show>
      </Show>
      <PageLinks file={props.file} page={props.page} scale={props.layoutScale} />
      <AnnotationLayer paper={props.paper} page={props.page} scale={props.layoutScale} width={props.width} height={props.height} />
      <RegionTool file={props.file} page={props.page} scale={props.layoutScale} />
      <div class="link-layer">
        <For each={props.links ?? []}>
          {(l) => {
            const target = l.target;
            if (target.kind === "page") {
              let timer: number | undefined;
              return (
                <button
                  type="button"
                  class="link"
                  style={box(l.rect, props.layoutScale)}
                  aria-label={t("viewer.page_box") + ` ${target.page}`}
                  onClick={() => props.onInternalLink(target.page, target.top ?? null)}
                  onMouseEnter={(e) => {
                    const at = e.currentTarget.getBoundingClientRect();
                    timer = window.setTimeout(() => props.onLinkHover({ page: target.page, top: target.top ?? null }, at), 400);
                  }}
                  onMouseLeave={() => {
                    window.clearTimeout(timer);
                    props.onLinkHover(null, null);
                  }}
                />
              );
            }
            if (target.kind === "url") {
              return (
                <button
                  type="button"
                  class="link"
                  style={box(l.rect, props.layoutScale)}
                  title={t("viewer.link_external", { url: target.url })}
                  onClick={() => props.onExternalLink(target.url)}
                />
              );
            }
            return <span class="link unsupported" style={box(l.rect, props.layoutScale)} title={t("viewer.not_pdf_link")} />;
          }}
        </For>
      </div>
    </div>
  );
}

/** Transparent words over the drawing, for selecting and copying (P1.M2.VW.5). Each word carries
 *  its character range, so copied text comes from the Document engine, not from the DOM. */
function TextLayer(props: { text: PageText | undefined; scale: number; file: BlobRef; priority: () => number }): JSX.Element {
  let layer!: HTMLDivElement;
  createEffect(() => {
    const pt = props.text;
    // Read here, so that the words are made when they arrive (the page is known before its text).
    if (!pt || pt.words.length === 0) return;
    // The plain values: reading a word through the store costs more than making it.
    onCleanup(fillWords(layer, unwrap(pt), props.priority));
  });
  // A symbol the paper defines opens its card after a short pause (plan C5); not while selecting,
  // and not over a card that was opened by a click.
  let timer: number | undefined;
  let over: HTMLElement | null = null;
  onCleanup(() => window.clearTimeout(timer));
  const enter = (e: MouseEvent): void => {
    const span = (e.target as HTMLElement).closest<HTMLElement>(".text-layer span");
    if (span === over) return;
    over = span;
    window.clearTimeout(timer);
    if (peek()?.kind === "symbol") hoverLeave();
    const word = span?.textContent ?? "";
    if (!span || e.buttons !== 0 || !looksLikeSymbol(word)) return;
    timer = window.setTimeout(() => {
      void symbolsOf(props.file).then((all) => {
        const s = symbolFor(all, word);
        const open = peek();
        if (!s || over !== span || (open && !open.hover)) return;
        hoverStay();
        setPeek({ kind: "symbol", at: span.getBoundingClientRect(), file: props.file, symbol: s, hover: true });
      });
    }, HOVER_MS);
  };
  const leave = (): void => {
    over = null;
    window.clearTimeout(timer);
    if (peek()?.kind === "symbol") hoverLeave();
  };
  return (
    <div class="text-layer" ref={layer} style={{ "--scale": props.scale }} onMouseOver={enter} onMouseLeave={leave} />
  );
}

/** Text of the current selection: exactly the characters shown as selected, taken from the
 *  engine in reading order (soft-hyphenated line breaks joined, other line breaks become spaces). */
export function selectedText(texts: (page: number) => PageText | undefined): string | null {
  const ranges = selectionRanges(texts);
  if (ranges.length === 0) return null;
  const parts = ranges.map((r) => Array.from(texts(r.page)?.text ?? "").slice(r.start, r.end).join(""));
  return clean(parts.join("\n"));
}
