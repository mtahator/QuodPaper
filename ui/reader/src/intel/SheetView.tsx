// A supplementary sheet beside the paper (plan 2026-12-12 C7): CSV or TSV in a virtualised grid —
// only the rows in view are drawn, so 200 000 rows scroll smoothly; search, a filter per column,
// sort by a column (numbers as numbers).

import type { Attachment } from "@electropaper/bindings";
import { Icon, IconButton, Skeleton, t } from "@electropaper/kit";
import { For, type JSX, Show, createMemo, createResource, createSignal, onMount } from "solid-js";

import { blobUrl } from "../host";
import { parseDelimited, sheetView } from "./sheet";

const ROW = 26;
const EXTRA = 10;

export function SheetView(props: { file: Attachment; onClose: () => void }): JSX.Element {
  let box!: HTMLDivElement;
  let scroller: HTMLDivElement | undefined;
  const [rows] = createResource(
    () => props.file.file.hash,
    async (hash) => {
      const r = await fetch(blobUrl(hash));
      if (!r.ok) throw new Error(`${r.status}`);
      return parseDelimited(await r.text(), props.file.kind === "tsv" ? "\t" : ",");
    },
  );
  const head = (): string[] => rows()?.[0] ?? [];
  const body = createMemo(() => rows()?.slice(1) ?? []);
  const width = createMemo(() => Math.max(head().length, ...body().slice(0, 200).map((r) => r.length)));
  const [search, setSearch] = createSignal("");
  const [filters, setFilters] = createSignal<Record<number, string>>({});
  const [sort, setSort] = createSignal<{ col: number; dir: 1 | -1 } | null>(null);
  const kept = createMemo(() => sheetView(body(), { search: search(), filters: filters(), sort: sort() }));
  const [top, setTop] = createSignal(0);
  const [height, setHeight] = createSignal(600);
  const first = (): number => Math.max(0, Math.floor(top() / ROW) - EXTRA);
  const shown = createMemo(() => kept().slice(first(), first() + Math.ceil(height() / ROW) + 2 * EXTRA));
  const cols = (): number[] => Array.from({ length: width() }, (_, i) => i);

  onMount(() => box.focus());
  return (
    <aside class="sheet-view" role="dialog" aria-label={props.file.name} ref={box} tabIndex={-1} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), props.onClose())}>
      <header class="row">
        <Icon name="table" size={16} />
        <strong class="sheet-name">{props.file.name}</strong>
        <span class="muted small">{t("sheet.rows", { shown: kept().length, all: body().length })}</span>
        <span class="ep-spacer" />
        <IconButton icon="x" label={t("common.close")} shortcut="Esc" onClick={props.onClose} />
      </header>
      <input class="ep-input" type="search" aria-label={t("sheet.search")} placeholder={t("sheet.search")} value={search()} onInput={(e) => setSearch(e.currentTarget.value)} />
      <Show when={!rows.loading} fallback={<Skeleton lines={8} />}>
        <Show when={!rows.error} fallback={<p class="muted">{t("sheet.unreadable")}</p>}>
          <div
            class="sheet-scroll"
            ref={(el) => {
              scroller = el;
              queueMicrotask(() => setHeight(el.clientHeight || 600));
            }}
            onScroll={() => setTop(scroller?.scrollTop ?? 0)}
          >
            <div class="sheet-grid" style={{ "grid-template-columns": `repeat(${width()}, 140px)` }}>
              <For each={cols()}>
                {(c) => (
                  <button
                    type="button"
                    class="sheet-head"
                    aria-label={`${t("intel.sort_by")} ${head()[c] ?? ""}`}
                    onClick={() => setSort((s) => (s && s.col === c ? (s.dir === 1 ? { col: c, dir: -1 } : null) : { col: c, dir: 1 }))}
                  >
                    {head()[c] ?? ""}
                    <Show when={sort()?.col === c}>
                      <Icon name={sort()?.dir === 1 ? "chevron-down" : "chevron-right"} size={12} />
                    </Show>
                  </button>
                )}
              </For>
              <For each={cols()}>
                {(c) => (
                  <input
                    class="ep-input sheet-filter"
                    aria-label={t("sheet.filter", { column: head()[c] ?? String(c + 1) })}
                    placeholder={t("sheet.filter_short")}
                    value={filters()[c] ?? ""}
                    onInput={(e) => setFilters((f) => ({ ...f, [c]: e.currentTarget.value }))}
                  />
                )}
              </For>
            </div>
            <div class="sheet-body" style={{ height: `${kept().length * ROW}px` }}>
              <div class="sheet-grid" style={{ transform: `translateY(${first() * ROW}px)`, "grid-template-columns": `repeat(${width()}, 140px)` }}>
                <For each={shown()}>{(i) => <For each={cols()}>{(c) => <span class="sheet-cell">{body()[i]?.[c] ?? ""}</span>}</For>}</For>
              </div>
            </div>
          </div>
        </Show>
      </Show>
    </aside>
  );
}
