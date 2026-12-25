// Mentions and citation markers on a page (P1.M4.LNK.3, guideline §1 "quiet until asked"): a
// faint dotted underline; hover (after a short pause) or click shows the figure, table, equation
// or reference in a popover. A marker the engine is unsure of, or one the language model doubts,
// has a sparser underline. They sit above the PDF's own links, so the popover wins over a jump.
// Ctrl+drag (or Ctrl+click) picks a region of the page (P1.M4.OBJ.5).

import type { BlobRef, CitationMarker, Mention, PageQuad } from "@quodpaper/bindings";
import { t, primary, followPointer } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal, onCleanup, onMount } from "solid-js";

import { paperMoves } from "../viewer/rest";
import { hoverLeave, hoverStay, linksOf, setPeek } from "./state";
import { HOVER_MS } from "./symbol-hover";
import { firstShown, worthShowing } from "./targets";

function quadBox(q: PageQuad, scale: number): JSX.CSSProperties {
  const xs = q.p.map((p) => p.x);
  const ys = q.p.map((p) => p.y);
  return {
    left: `${Math.min(...xs) * scale}px`,
    top: `${Math.min(...ys) * scale}px`,
    width: `${(Math.max(...xs) - Math.min(...xs)) * scale}px`,
    height: `${(Math.max(...ys) - Math.min(...ys)) * scale}px`,
  };
}

export function PageLinks(props: { file: BlobRef; page: number; scale: number }): JSX.Element {
  const [mentions, setMentions] = createSignal<Mention[]>([]);
  const [citations, setCitations] = createSignal<CitationMarker[]>([]);
  let timer: number | undefined;
  let gone = false;
  onMount(() => {
    const calledOff = paperMoves.atRest(() => {
      void linksOf(props.file, props.page).then((l) => {
        // Answered while the next page is already scrolled to: shown when that comes to rest.
        paperMoves.atRest(() => {
          if (gone) return;
          setMentions(l.mentions.filter((m) => worthShowing(m.targets)));
          setCitations(l.citations);
        });
      });
    });
    onCleanup(calledOff);
  });
  onCleanup(() => {
    gone = true;
    window.clearTimeout(timer);
  });

  // The popover opens at once on the first thing the mention names that is in this paper.
  const openMention = (m: Mention, at: DOMRect, hover = false): void => {
    setPeek({ kind: "mention", at, file: props.file, mention: m, index: firstShown(m.targets ?? []), hover });
  };
  const unsure = (c: CitationMarker): boolean => (c.confidence ?? 1) < 1 || c.review?.verdict === "unsure";
  const reviewed = (c: { review?: { verdict: string } | null }): boolean => !!c.review && c.review.verdict !== "unsure";
  const hover = (f: () => void): void => {
    window.clearTimeout(timer);
    timer = window.setTimeout(f, HOVER_MS);
  };

  return (
    <div class="link-marks" aria-hidden="false">
      <For each={mentions()}>
        {(m) => (
          <For each={m.quads}>
            {(q) => (
              <button
                type="button"
                class="mention"
                classList={{ unsure: (m.targets ?? []).some((x) => x.review?.verdict === "unsure"), reviewed: (m.targets ?? []).some((x) => reviewed(x)) }}
                style={quadBox(q, props.scale)}
                aria-label={`${m.text}: ${t("intel.show")}`}
                onClick={(e) => openMention(m, e.currentTarget.getBoundingClientRect())}
                onMouseEnter={(e) => {
                  hoverStay();
                  const at = e.currentTarget.getBoundingClientRect();
                  hover(() => openMention(m, at, true));
                }}
                onMouseLeave={() => {
                  window.clearTimeout(timer);
                  hoverLeave();
                }}
              />
            )}
          </For>
        )}
      </For>
      <For each={citations()}>
        {(c) => (
          <For each={c.quads}>
            {(q) => (
              <button
                type="button"
                class="mention citation"
                classList={{ unsure: unsure(c), reviewed: reviewed(c) }}
                style={quadBox(q, props.scale)}
                aria-label={`${c.text}: ${t("intel.show_reference")}`}
                onClick={(e) => setPeek({ kind: "citation", at: e.currentTarget.getBoundingClientRect(), file: props.file, marker: c })}
                onMouseEnter={(e) => {
                  hoverStay();
                  const at = e.currentTarget.getBoundingClientRect();
                  hover(() => setPeek({ kind: "citation", at, file: props.file, marker: c, hover: true }));
                }}
                onMouseLeave={() => {
                  window.clearTimeout(timer);
                  hoverLeave();
                }}
              />
            )}
          </For>
        )}
      </For>
    </div>
  );
}

/** Ctrl+drag or Ctrl+click on the page: pick a region (snaps to the object under it). */
export function RegionTool(props: { file: BlobRef; page: number; scale: number }): JSX.Element {
  let host!: HTMLDivElement;
  const [drag, setDrag] = createSignal<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  onMount(() => {
    const page = host.parentElement;
    if (!page) return;
    const down = (e: PointerEvent): void => {
      if (!primary(e) || e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      const r = page.getBoundingClientRect();
      const pt = (ev: PointerEvent): { x: number; y: number } => ({ x: (ev.clientX - r.left) / props.scale, y: (ev.clientY - r.top) / props.scale });
      const s = pt(e);
      setDrag({ x0: s.x, y0: s.y, x1: s.x, y1: s.y });
      const move = (ev: PointerEvent): void => {
        const p = pt(ev);
        setDrag({ x0: s.x, y0: s.y, x1: p.x, y1: p.y });
      };
      const up = (ev: PointerEvent, cancelled: boolean): void => {
        const d = drag();
        setDrag(null);
        if (!d || cancelled) return;
        const rect = { x0: Math.min(d.x0, d.x1), y0: Math.min(d.y0, d.y1), x1: Math.max(d.x0, d.x1), y1: Math.max(d.y0, d.y1) };
        const at = new DOMRect(r.left + rect.x0 * props.scale, r.top + rect.y0 * props.scale, (rect.x1 - rect.x0) * props.scale, (rect.y1 - rect.y0) * props.scale);
        // A click (tiny drag) picks the object under the point.
        const click = (rect.x1 - rect.x0) * props.scale < 4 && (rect.y1 - rect.y0) * props.scale < 4;
        setPeek({ kind: "region", at: click ? new DOMRect(ev.clientX, ev.clientY, 1, 1) : at, file: props.file, page: props.page, rect: click ? { x0: s.x, y0: s.y, x1: s.x, y1: s.y } : rect });
      };
      followPointer({ move, end: up });
    };
    page.addEventListener("pointerdown", down, true);
    onCleanup(() => page.removeEventListener("pointerdown", down, true));
  });
  return (
    <div class="region-host" ref={host}>
      <Show when={drag()}>
        {(d) => (
          <div
            class="region-drag"
            style={{
              left: `${Math.min(d().x0, d().x1) * props.scale}px`,
              top: `${Math.min(d().y0, d().y1) * props.scale}px`,
              width: `${Math.abs(d().x1 - d().x0) * props.scale}px`,
              height: `${Math.abs(d().y1 - d().y0) * props.scale}px`,
            }}
          />
        )}
      </Show>
    </div>
  );
}
