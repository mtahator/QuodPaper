// The cross-paper matrix (plan 2026-12-12 C9): the chosen papers as rows, questions as columns;
// each cell from its paper only, with the quote it rests on, or "Not stated". It fills one cell at
// a time and can be stopped; it copies or saves as CSV or Markdown.

import type { Paper } from "@electropaper/bindings";
import { Button, Dialog, type MessageKey, showToast, t } from "@electropaper/kit";
import { save } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { For, type JSX, Show, createSignal, onCleanup } from "solid-js";

import { canExplain } from "../assistant/explain";
import { bus, cancelCall } from "../host";
import { type Cell, type Column, type MatrixKind, PRESETS, cellKey, matrixTable } from "../intel/matrix";
import { exportTable } from "../intel/table-export";
import { titleOf } from "../library";

const KINDS: MatrixKind[] = ["datasets", "metrics", "baselines", "hyperparameters", "population", "intervention", "comparison", "outcome"];

export function MatrixSheet(props: { papers: Paper[]; onClose: () => void; onOpenAt: (p: Paper, page: number, y: number) => void; onError: (e: unknown) => void }): JSX.Element {
  const [columns, setColumns] = createSignal<Column[]>(PRESETS[0]?.kinds.map((kind) => ({ kind })) ?? []);
  const [custom, setCustom] = createSignal("");
  const [cells, setCells] = createSignal<ReadonlyMap<string, Cell>>(new Map());
  const [running, setRunning] = createSignal<string | null>(null);
  let stopped = false;
  const name = (c: Column): string => (c.kind === "custom" ? (c.question ?? "") : t(`matrix.kind.${c.kind}` as MessageKey));
  const has = (k: MatrixKind): boolean => columns().some((c) => c.kind === k);
  const toggle = (k: MatrixKind): void => {
    setColumns((cs) => (cs.some((c) => c.kind === k) ? cs.filter((c) => c.kind !== k) : [...cs, { kind: k }]));
    // Cells are kept by column number: a new set of columns starts again.
    setCells(new Map());
  };
  const addCustom = (): void => {
    const q = custom().trim();
    if (!q) return;
    setColumns((cs) => [...cs, { kind: "custom", question: q }]);
    setCustom("");
  };
  const stop = (): void => {
    stopped = true;
    const id = running();
    if (id) void cancelCall(id);
  };
  onCleanup(stop);
  const fill = async (): Promise<void> => {
    stopped = false;
    const cols = columns();
    for (const p of props.papers) {
      for (let c = 0; c < cols.length; c += 1) {
        if (stopped) return;
        const key = cellKey(p.id, c);
        if (cells().has(key)) continue;
        const id = crypto.randomUUID();
        setRunning(id);
        try {
          const cell = await bus("knowledge.matrix_cell", { paper: p.id, column: cols[c] as Column }, { id });
          setCells((m) => new Map(m).set(key, cell));
        } catch (e) {
          if (stopped) return;
          props.onError(e);
          return;
        } finally {
          setRunning(null);
        }
      }
    }
  };
  const words = { paper: t("matrix.paper"), notStated: t("matrix.not_stated"), page: (n: number) => t("explain.page_chip", { n }) };
  const table = (): ReturnType<typeof matrixTable> =>
    matrixTable(
      props.papers.map((p) => ({ id: p.id, title: titleOf(p) })),
      columns().map(name),
      cells(),
      words,
    );
  const copy = (f: "csv" | "markdown"): void => void navigator.clipboard.writeText(exportTable(table(), f)).then(() => showToast(t("table.copied_as", { format: t(`table.format.${f}`) })));
  const saveAs = async (f: "csv" | "markdown"): Promise<void> => {
    const ext = f === "csv" ? "csv" : "md";
    const path = await save({ title: t("table.save_as", { format: t(`table.format.${f}`) }), defaultPath: `matrix.${ext}`, filters: [{ name: t(`table.format.${f}`), extensions: [ext] }] });
    if (!path) return;
    await invoke("save_text_file", { path, contents: exportTable(table(), f) });
    showToast(t("intel.saved_csv"));
  };
  const done = (): number => cells().size;
  const all = (): number => props.papers.length * columns().length;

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
            when={running()}
            fallback={
              <Button variant="primary" icon="sparkles" disabled={!canExplain() || columns().length === 0 || done() >= all()} onClick={() => void fill()}>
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
        <fieldset class="matrix-columns" disabled={!!running()}>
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
        <Show when={!canExplain()}>
          <p class="muted">{t("ask.no_model")}</p>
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
                      {(_, c) => {
                        const cell = (): Cell | undefined => cells().get(cellKey(p.id, c()));
                        return (
                          <td class="matrix-cell" data-status={cell()?.status ?? "empty"}>
                            <Show when={cell()} fallback={<span class="muted">…</span>}>
                              {(x) => (
                                <Show when={x().status === "stated"} fallback={<span class="muted">{t("matrix.not_stated")}</span>}>
                                  <span>{x().value}</span>
                                  <Show when={x().page}>
                                    {(pg) => (
                                      <button type="button" class="loc-chip" onClick={() => (props.onClose(), props.onOpenAt(p, pg(), 0))}>
                                        {t("explain.page_chip", { n: pg() })}
                                      </button>
                                    )}
                                  </Show>
                                  <q class="methods-quote">{x().quote}</q>
                                </Show>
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
