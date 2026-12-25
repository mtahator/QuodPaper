// Every highlight and comment of the library in one place (P1.M7.UI.4): filter by paper, colour,
// category or words; a click opens the paper at the passage.

import type { Paper } from "@quodpaper/bindings";
import { EmptyState, type MessageKey, Skeleton, t } from "@quodpaper/kit";
import { For, type JSX, Show, createMemo, createSignal, onMount } from "solid-js";

import { bus } from "../host";
import { titleOf } from "../library";
import { type MarkRow, colorsOf, filterRows } from "./highlights";
import { PlaceChip } from "./PlaceChip";

const CATEGORIES = ["definition", "method", "result", "question", "to_check"];

export function HighlightsView(props: { onOpenAt: (p: Paper, page: number, y: number) => void; onError: (e: unknown) => void }): JSX.Element {
  const [rows, setRows] = createSignal<MarkRow[] | null>(null);
  const [papers, setPapers] = createSignal<Paper[]>([]);
  const [paper, setPaper] = createSignal<string | null>(null);
  const [color, setColor] = createSignal<string | null>(null);
  const [category, setCategory] = createSignal<string | null>(null);
  const [words, setWords] = createSignal("");
  onMount(() =>
    void (async () => {
      const ps = await bus("workspace.list_papers", {});
      setPapers(ps);
      const sets = await bus("document.annotations_of_papers", { papers: ps.map((p) => ({ paper: p.id, file: p.file })) });
      const titles = new Map(ps.map((p) => [p.id, titleOf(p)]));
      setRows(
        sets.flatMap((set) =>
          set.annotations.map((a) => ({ paper: set.paper, title: titles.get(set.paper) ?? "", id: a.id, page: a.page, y: Math.min(a.rect.y0, a.rect.y1), kind: a.kind, color: a.color, category: a.category ?? null, text: a.text ?? null, body: a.body ?? "" })),
        ),
      );
    })().catch(props.onError),
  );
  const shown = createMemo(() => filterRows(rows() ?? [], { paper: paper(), color: color(), category: category(), words: words() }));
  const open = (r: MarkRow): void => {
    const p = papers().find((x) => x.id === r.paper);
    if (p) props.onOpenAt(p, r.page, Math.max(0, r.y - 40));
  };

  return (
    <section class="highlights-view" aria-label={t("highlights.title")}>
      <header class="highlights-tools">
        <h2>{t("highlights.title")}</h2>
        <input class="ep-input" type="search" aria-label={t("highlights.search")} placeholder={t("highlights.search")} value={words()} onInput={(e) => setWords(e.currentTarget.value)} />
        <select class="ep-input" aria-label={t("highlights.paper")} onChange={(e) => setPaper(e.currentTarget.value || null)}>
          <option value="">{t("highlights.all_papers")}</option>
          <For each={papers().filter((p) => (rows() ?? []).some((r) => r.paper === p.id))}>{(p) => <option value={p.id}>{titleOf(p)}</option>}</For>
        </select>
        <select class="ep-input" aria-label={t("highlights.category")} onChange={(e) => setCategory(e.currentTarget.value || null)}>
          <option value="">{t("highlights.all_categories")}</option>
          <For each={CATEGORIES}>{(c) => <option value={c}>{t(`annot.category.${c}` as MessageKey)}</option>}</For>
        </select>
        <div class="highlights-colors" role="group" aria-label={t("highlights.color")}>
          <For each={colorsOf(rows() ?? [])}>
            {(c) => (
              <button type="button" class="swatch" classList={{ active: color() === c }} style={{ background: c }} aria-label={c} aria-pressed={color() === c} onClick={() => setColor(color() === c ? null : c)} />
            )}
          </For>
        </div>
      </header>
      <Show when={rows()} fallback={<Skeleton lines={4} />}>
        <p class="muted small" role="status">
          {t("highlights.count", { n: shown().length, all: rows()?.length ?? 0 })}
        </p>
        <Show when={shown().length > 0} fallback={<EmptyState icon="highlighter" text={t("highlights.none")} />}>
          <ul class="highlights-list">
            <For each={shown()}>
              {(r, i) => (
                <>
                  <Show when={i() === 0 || shown()[i() - 1]?.paper !== r.paper}>
                    <li class="highlights-paper">{r.title}</li>
                  </Show>
                  <li>
                    <button type="button" class="highlight-row" onClick={() => open(r)}>
                      <span class="highlight-dot" style={{ background: r.color }} />
                      <span class="highlight-text">
                        <Show when={r.text}>
                          <q>{r.text}</q>
                        </Show>
                        <Show when={r.body}>
                          <span class="muted"> {r.body}</span>
                        </Show>
                      </span>
                      <PlaceChip page={r.page} />
                    </button>
                  </li>
                </>
              )}
            </For>
          </ul>
        </Show>
      </Show>
    </section>
  );
}
