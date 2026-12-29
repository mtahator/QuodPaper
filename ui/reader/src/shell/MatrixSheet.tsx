// The cross-paper matrix (plan 2026-12-12 C9): the chosen papers as rows, questions as columns;
// each cell from its paper only, with the quote it rests on, or "Not stated". The cells that are kept
// show at once; the others are filled a few at a time, which can be stopped. It copies or saves as
// CSV or Markdown.

import type { Paper } from "@quodpaper/bindings";
import { Button, Dialog, IconButton, type MessageKey, showToast, t } from "@quodpaper/kit";
import { save } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { For, type JSX, type Setter, Show, createEffect, createSignal, on, onCleanup } from "solid-js";

import { canExplain } from "../assistant/explain";
import { bus, cancelCall } from "../host";
import { type Cell, type Column, type MatrixKind, PRESETS, type Todo, type Went, cellKey, fillAll, matrixTable, missing, unproven } from "../intel/matrix";
import { exportTable } from "../intel/table-export";
import { titleOf } from "../library";
import { failureOf, needsModel } from "./engine-call";
import { NoModel } from "./NoModel";
import { PlaceChip } from "./PlaceChip";
import { copyText } from "../text/copy";

const KINDS: MatrixKind[] = ["datasets", "metrics", "baselines", "hyperparameters", "population", "intervention", "comparison", "outcome"];

export function MatrixSheet(props: { papers: Paper[]; onClose: () => void; onOpenAt: (p: Paper, page: number, y: number) => void; onError: (e: unknown) => void }): JSX.Element {
  const [columns, setColumns] = createSignal<Column[]>(PRESETS[0]?.kinds.map((kind) => ({ kind })) ?? []);
  const [custom, setCustom] = createSignal("");
  const [cells, setCells] = createSignal<ReadonlyMap<string, Cell>>(new Map());
  /** Cells that failed, and those being made. */
  const [failed, setFailed] = createSignal<ReadonlySet<string>>(new Set());
  const [making, setMaking] = createSignal<ReadonlySet<string>>(new Set());
  const [filling, setFilling] = createSignal(false);
  const [atOnce, setAtOnce] = createSignal(1);
  /** The calls under way, to stop them. */
  const calls = new Set<string>();
  let stopped = false;
  let left = false;
  const name = (c: Column): string => (c.kind === "custom" ? (c.question ?? "") : t(`matrix.kind.${c.kind}` as MessageKey));
  const has = (k: MatrixKind): boolean => columns().some((c) => c.kind === k);
  const toggle = (k: MatrixKind): void => {
    setColumns((cs) => (cs.some((c) => c.kind === k) ? cs.filter((c) => c.kind !== k) : [...cs, { kind: k }]));
  };
  const addCustom = (): void => {
    const q = custom().trim();
    if (!q) return;
    if (!columns().some((c) => c.kind === "custom" && c.question === q)) setColumns((cs) => [...cs, { kind: "custom", question: q }]);
    setCustom("");
  };
  const stop = (): void => {
    stopped = true;
    for (const id of calls) void cancelCall(id);
  };
  onCleanup(() => {
    left = true;
    stop();
  });
  const ids = (): string[] => props.papers.map((p) => p.id);
  /** Take the cells that are kept already; the model is not asked. */
  const takeKept = async (cols: Column[]): Promise<void> => {
    if (cols.length === 0) return;
    const kept = await bus("knowledge.matrix_kept", { papers: ids(), columns: cols });
    if (left) return;
    setAtOnce(kept.at_once);
    setCells((m) => {
      const all = new Map(m);
      for (const k of kept.cells) {
        const key = cellKey(k.cell.paper, cols[k.column] as Column);
        if (!all.has(key)) all.set(key, k.cell);
      }
      return all;
    });
  };
  createEffect(on(columns, (cols) => void takeKept(cols).catch(props.onError)));
  const change = (set: Setter<ReadonlySet<string>>, key: string, there: boolean): void => {
    set((s) => {
      const all = new Set(s);
      if (there) all.add(key);
      else all.delete(key);
      return all;
    });
  };
  const make = async ({ paper, column }: Todo, again = false): Promise<Went> => {
    const key = cellKey(paper, column);
    const id = crypto.randomUUID();
    calls.add(id);
    change(setFailed, key, false);
    change(setMaking, key, true);
    try {
      const cell = await bus("knowledge.matrix_cell", { paper, column, again }, { id });
      setCells((m) => new Map(m).set(key, cell));
      return stopped ? "stop" : "done";
    } catch (e) {
      const failure = failureOf(e);
      if (stopped || failure.kind === "cancelled") return "stop";
      if (needsModel(failure.kind)) {
        props.onError(e);
        return "stop";
      }
      change(setFailed, key, true);
      return "failed";
    } finally {
      calls.delete(id);
      change(setMaking, key, false);
    }
  };
  /** Fill what is missing, or make one cell again. */
  const run = async (work: () => Promise<unknown>): Promise<void> => {
    if (filling()) return;
    stopped = false;
    setFilling(true);
    await work().catch((e) => left || props.onError(e));
    setFilling(false);
  };
  const fill = (): Promise<void> =>
    run(async () => {
      const cols = columns();
      // Which model answers may have changed since the sheet was opened.
      await takeKept(cols);
      if (stopped) return;
      await fillAll(missing(ids(), cols, cells()), atOnce(), (one) => make(one));
    });
  const again = (one: Todo): void => void run(() => make(one, true));
  const words = { paper: t("matrix.paper"), say: t, page: (n: number) => t("explain.page_chip", { n }) };
  const table = (): ReturnType<typeof matrixTable> =>
    matrixTable(
      props.papers.map((p) => ({ id: p.id, title: titleOf(p) })),
      columns().map((column) => ({ column, name: name(column) })),
      cells(),
      words,
    );
  const copy = (f: "csv" | "markdown"): void => copyText(exportTable(table(), f), t("table.copied_as", { format: t(`table.format.${f}`) }));
  const saveAs = async (f: "csv" | "markdown"): Promise<void> => {
    const ext = f === "csv" ? "csv" : "md";
    const path = await save({ title: t("table.save_as", { format: t(`table.format.${f}`) }), defaultPath: `matrix.${ext}`, filters: [{ name: t(`table.format.${f}`), extensions: [ext] }] });
    if (!path) return;
    await invoke("save_text_file", { path, contents: exportTable(table(), f) });
    showToast(t("intel.saved_csv"));
  };
  const all = (): number => props.papers.length * columns().length;
  const done = (): number => all() - missing(ids(), columns(), cells()).length;

  return (
    <Dialog
      size="lg"
      title={t("matrix.title", { n: props.papers.length })}
      onCancel={props.onClose}
      actions={
        <>
          <Button onClick={() => copy("markdown")} disabled={done() === 0}>
            {t("table.copy_as", { format: t("table.format.markdown") })}
          </Button>
          <Button onClick={() => void saveAs("csv").catch(props.onError)} disabled={done() === 0}>
            {t("table.save_as", { format: t("table.format.csv") })}
          </Button>
          <Show
            when={filling()}
            fallback={
              <Button variant="primary" icon="sparkles" disabled={!canExplain("reading") || columns().length === 0 || done() >= all()} onClick={() => void fill()}>
                {done() > 0 ? t("matrix.go_on") : t("matrix.fill")}
              </Button>
            }
          >
            <Button onClick={stop}>{t("explain.stop")}</Button>
          </Show>
          <Button onClick={props.onClose}>{t("common.close")}</Button>
        </>
      }
    >
      <div class="matrix-sheet">
        <fieldset class="matrix-columns" disabled={filling()}>
          <legend>{t("matrix.columns")}</legend>
          <For each={KINDS}>
            {(k) => (
              <label class="runs-option">
                <input type="checkbox" checked={has(k)} onChange={() => toggle(k)} />
                {t(`matrix.kind.${k}` as MessageKey)}
              </label>
            )}
          </For>
          <form
            class="row"
            onSubmit={(e) => {
              e.preventDefault();
              addCustom();
            }}
          >
            <input class="ep-input" aria-label={t("matrix.custom")} placeholder={t("matrix.custom")} value={custom()} onInput={(e) => setCustom(e.currentTarget.value)} />
            <Button type="submit" disabled={!custom().trim()}>
              {t("matrix.add_column")}
            </Button>
          </form>
        </fieldset>
        <Show when={!canExplain("reading")}>
          <div class="muted">
            <NoModel leave={props.onClose} />
          </div>
        </Show>
        <p class="muted small" role="status">
          {t("matrix.progress", { done: done(), all: all() })} · {t("matrix.facts")}
        </p>
        <div class="table-scroll scroll-x">
          <table class="data-table matrix-table">
            <thead>
              <tr>
                <th>{t("matrix.paper")}</th>
                <For each={columns()}>{(c) => <th>{name(c)}</th>}</For>
              </tr>
            </thead>
            <tbody>
              <For each={props.papers}>
                {(p) => (
                  <tr>
                    <th scope="row" data-paper={p.id}>
                      {titleOf(p)}
                    </th>
                    <For each={columns()}>
                      {(c) => {
                        const key = cellKey(p.id, c);
                        const cell = (): Cell | undefined => (making().has(key) ? undefined : cells().get(key));
                        const broken = (): boolean => failed().has(key);
                        return (
                          <td class="matrix-cell" data-status={broken() ? "failed" : (cell()?.status ?? "empty")}>
                            <Show when={broken()}>
                              <span class="muted">{t("matrix.failed")}</span>{" "}
                              <Button disabled={filling()} onClick={() => again({ paper: p.id, column: c })}>
                                {t("matrix.try_again")}
                              </Button>
                            </Show>
                            <Show when={!broken() && cell()} fallback={<Show when={!broken()}><span class="muted">…</span></Show>}>
                              {(x) => (
                                <>
                                <Show when={x().status !== "stated"}>
                                  <span class="muted">{t(unproven(x()))} </span>
                                </Show>
                                <Show when={x().value}>
                                  <span>{x().value}</span>
                                </Show>
                                <For each={[x().quote ? { quote: x().quote, page: x().page } : null, x().names ?? null]}>
                                  {(q) => (
                                    <Show when={q}>
                                      {(q) => (
                                        <>
                                          <Show when={q().page}>
                                            {(pg) => <PlaceChip page={pg()} onClick={() => (props.onClose(), props.onOpenAt(p, pg(), 0))} />}
                                          </Show>
                                          <q class="methods-quote">{q().quote}</q>
                                        </>
                                      )}
                                    </Show>
                                  )}
                                </For>
                                <IconButton size="sm" class="matrix-again" icon="refresh" label={t("matrix.make_again")} disabled={filling() || !canExplain("reading")} onClick={() => again({ paper: p.id, column: c })} />
                                </>
                              )}
                            </Show>
                          </td>
                        );
                      }}
                    </For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      </div>
    </Dialog>
  );
}
