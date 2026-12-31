// The cross-paper matrix (plan 2026-12-12 C9; design `docs/design/matrix-page.md`): a page of its
// own over the whole Library. The chosen papers are rows, questions are columns; each cell is from its
// paper only, with the words it rests on, or "Not stated". The cells that are kept show at once; the
// others are filled a few at a time, which can be stopped. Questions stay for the next time, and the
// page stays open while one of its papers is read.

import type { Paper } from "@quodpaper/bindings";
import { Button, Icon, IconButton, type MenuItem, type MessageKey, dialogOpen, kept, openMenu, openedMenu, showToast, t } from "@quodpaper/kit";
import { save } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { For, type JSX, type Setter, Show, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";

import { canExplain } from "../assistant/explain";
import { bus, cancelCall } from "../host";
import { type Cell, type Column, KIND_GROUPS, type MatrixKind, type Todo, type Went, asked, cellKey, columnKey, fillAll, isColumns, matrixTable, missing, moved, unproven } from "../intel/matrix";
import { exportTable } from "../intel/table-export";
import { titleOf } from "../library";
import { copyText } from "../text/copy";
import { failureOf, needsModel } from "./engine-call";
import { NoModel } from "./NoModel";
import { PlaceChip } from "./PlaceChip";

/** The papers being compared, while the page is open. */
export const [matrixOf, setMatrixOf] = createSignal<Paper[] | null>(null);

const keptColumns = kept<Column[]>("ep.matrix-columns", KIND_GROUPS[0].kinds.map((kind) => ({ kind })), isColumns);
const keptQuotes = kept("ep.matrix-quotes", true, (v) => typeof v === "boolean");
const keptAsk = kept("ep.matrix-ask", true, (v) => typeof v === "boolean");
/** What is being typed stays when a paper is opened from here. */
const [draft, setDraft] = createSignal("");

export function MatrixPage(props: { papers: Paper[]; onClose: () => void; onOpenAt: (p: Paper, page: number, y: number) => void; onError: (e: unknown) => void }): JSX.Element {
  let page!: HTMLDivElement;
  let field: HTMLTextAreaElement | undefined;
  let scroll!: HTMLDivElement;
  const [columns, setColumns] = createSignal<Column[]>(keptColumns.read());
  const [cells, setCells] = createSignal<ReadonlyMap<string, Cell>>(new Map());
  /** Cells that failed, and those being made. */
  const [failed, setFailed] = createSignal<ReadonlySet<string>>(new Set());
  const [making, setMaking] = createSignal<ReadonlySet<string>>(new Set());
  const [filling, setFilling] = createSignal(false);
  const [atOnce, setAtOnce] = createSignal(1);
  const [quotes, setQuotes] = createSignal(keptQuotes.read());
  const [asking, setAsking] = createSignal(keptAsk.read());
  /** The question whose words are being changed. */
  const [editing, setEditing] = createSignal<string | null>(null);
  /** The calls under way, to stop them; what is still to be filled in this run. */
  const calls = new Set<string>();
  let queue: Todo[] = [];
  let stopped = false;
  let left = false;
  createEffect(on(columns, (cs) => keptColumns.write(cs), { defer: true }));

  const name = (c: Column): string => (c.kind === "custom" ? (c.question ?? "") : t(`matrix.kind.${c.kind}` as MessageKey));
  const has = (k: MatrixKind): boolean => columns().some((c) => c.kind === k);
  const toggle = (k: MatrixKind): void => void setColumns((cs) => (cs.some((c) => c.kind === k) ? cs.filter((c) => c.kind !== k) : [...cs, { kind: k }]));
  const drop = (c: Column): void => void setColumns((cs) => cs.filter((x) => columnKey(x) !== columnKey(c)));

  const stop = (): void => {
    stopped = true;
    queue = [];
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
    const there = await bus("knowledge.matrix_kept", { papers: ids(), columns: cols });
    if (left) return;
    setAtOnce(there.at_once);
    setCells((m) => {
      const all = new Map(m);
      for (const k of there.cells) {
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
    // Taken out while it waited.
    if (!columns().some((c) => columnKey(c) === columnKey(column))) return "done";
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
  const run = async (work: () => Promise<unknown>): Promise<void> => {
    if (filling()) return;
    stopped = false;
    setFilling(true);
    await work().catch((e) => left || props.onError(e));
    setFilling(false);
  };
  /** Fill what is missing in these columns. While a run goes on, they join it. */
  const fill = async (cols: Column[]): Promise<void> => {
    if (filling()) {
      await takeKept(cols).catch(props.onError);
      const there = new Set(queue.map((x) => cellKey(x.paper, x.column)));
      if (!stopped) queue.push(...missing(ids(), cols, cells()).filter((x) => !there.has(cellKey(x.paper, x.column))));
      if (filling() || stopped) return;
      // The run ended meanwhile.
    }
    await run(async () => {
      // Which model answers may have changed since the page was opened.
      await takeKept(cols);
      if (stopped) return;
      queue = missing(ids(), cols, cells());
      await fillAll(queue, atOnce(), (one) => make(one));
      queue = [];
    });
  };
  const again = (one: Todo): void => void run(() => make(one, true));

  /** The lines typed become columns, and are asked at once when a model is there. */
  const submit = (): void => {
    const made = asked(draft());
    const [first, ...rest] = made;
    if (!first) return;
    const was = editing();
    setColumns((cs) => {
      const all = was ? cs.map((c) => (columnKey(c) === was ? first : c)) : cs;
      const keys = new Set<string>();
      return [...all, ...(was ? rest : made)].filter((c) => !keys.has(columnKey(c)) && keys.add(columnKey(c)));
    });
    setDraft("");
    setEditing(null);
    requestAnimationFrame(() => {
      const heads = [...scroll.querySelectorAll<HTMLElement>("thead th[data-column]")];
      heads.find((h) => h.dataset.column === columnKey(first))?.scrollIntoView({ block: "nearest", inline: "nearest" });
    });
    if (canExplain("reading")) void fill(made);
  };
  const edit = (c: Column): void => {
    setEditing(columnKey(c));
    setDraft(c.question ?? "");
    showAsk(true);
    requestAnimationFrame(() => (field?.focus(), field?.select()));
  };
  const showAsk = (on: boolean): void => {
    setAsking(on);
    keptAsk.write(on);
  };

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

  const columnMenu = (c: Column, i: number, at: DOMRect): void => {
    const move = (to: number) => (): void => void setColumns((cs) => moved(cs, i, to));
    const items: MenuItem[] = [
      ...(c.kind === "custom" ? [{ label: t("matrix.edit_question"), icon: "pencil" as const, run: () => edit(c) }] : []),
      { label: t("matrix.move_left"), icon: "arrow-left", disabled: i === 0, run: move(i - 1) },
      { label: t("matrix.move_right"), icon: "arrow-right", disabled: i === columns().length - 1, run: move(i + 1) },
      { separator: true },
      { label: t("matrix.drop_column"), icon: "trash", run: () => drop(c) },
    ];
    openMenu(t("matrix.column_menu"), items, at);
  };

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    (field ?? page).focus();
    // Esc goes back, wherever the keys are; first it ends what is being changed or typed.
    const key = (e: KeyboardEvent): void => {
      if (e.key !== "Escape" || e.isComposing || dialogOpen() || openedMenu()) return;
      e.preventDefault();
      e.stopPropagation();
      if (editing()) (setEditing(null), setDraft(""));
      else if (document.activeElement === field && draft().trim()) page.focus();
      else props.onClose();
    };
    window.addEventListener("keydown", key, true);
    onCleanup(() => {
      window.removeEventListener("keydown", key, true);
      requestAnimationFrame(() => before?.isConnected && before.focus({ preventScroll: true }));
    });
  });

  return (
    <div class="matrix-page" role="region" aria-label={t("matrix.title", { n: props.papers.length })} tabIndex={-1} ref={page}>
      <header class="matrix-head">
        <IconButton icon="arrow-left" label={t("matrix.back")} shortcut="Esc" onClick={props.onClose} />
        <h2>{t("matrix.title", { n: props.papers.length })}</h2>
        <span class="muted small matrix-count" role="status">
          {t("matrix.progress", { done: done(), all: all() })}
        </span>
        <span class="ep-spacer" />
        <IconButton icon="message-square" label={t(asking() ? "matrix.hide_questions" : "matrix.show_questions")} pressed={asking()} onClick={() => showAsk(!asking())} />
        <IconButton icon="quote" label={t(quotes() ? "matrix.hide_quotes" : "matrix.show_quotes")} pressed={quotes()} onClick={() => (keptQuotes.write(!quotes()), setQuotes(!quotes()))} />
        <Button
          icon="file-down"
          class="matrix-export"
          aria-haspopup="menu"
          disabled={done() === 0}
          onClick={(e) =>
            openMenu(
              t("matrix.export"),
              [
                ...(["markdown", "csv"] as const).map((f) => ({ label: t("table.copy_as", { format: t(`table.format.${f}`) }), icon: "copy" as const, run: () => copy(f) })),
                { separator: true },
                ...(["csv", "markdown"] as const).map((f) => ({ label: t("table.save_as", { format: t(`table.format.${f}`) }), icon: "file-down" as const, run: () => void saveAs(f).catch(props.onError) })),
              ],
              e.currentTarget.getBoundingClientRect(),
            )
          }
        >
          {t("matrix.export")}
        </Button>
        {/* One button in both states, so that the keys stay on it. */}
        <Show when={filling() || all() === 0 || done() < all()}>
          <Button variant={filling() ? "secondary" : "primary"} class="matrix-fill" icon={filling() ? "x" : "sparkles"} disabled={!filling() && (!canExplain("reading") || columns().length === 0)} onClick={() => (filling() ? stop() : void fill(columns()))}>
            {filling() ? t("explain.stop") : done() > 0 ? t("matrix.go_on") : t("matrix.fill")}
          </Button>
        </Show>
      </header>
      <div class="matrix-progress" classList={{ going: filling() }} aria-hidden="true">
        <span style={{ width: `${all() ? (100 * done()) / all() : 0}%` }} />
      </div>
      <Show when={!canExplain("reading")}>
        <NoModel leave={props.onClose} />
      </Show>
      <Show when={asking()}>
        <section class="matrix-ask" aria-label={t("matrix.columns")}>
          <form
            class="matrix-card"
            onSubmit={(e) => {
              e.preventDefault();
              submit();
            }}
          >
            {/* The words stand behind the field too, which grows with them. */}
            <div class="matrix-field" data-words={`${draft()}\n`}>
              <textarea
                rows="2"
                dir="auto"
                aria-label={t("matrix.custom")}
                placeholder={t("matrix.custom_example")}
                ref={(el) => {
                  field = el;
                  onCleanup(() => (field = undefined));
                }}
                value={draft()}
                onInput={(e) => setDraft(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
                  e.preventDefault();
                  submit();
                }}
              />
            </div>
            <div class="matrix-card-foot">
              <span class="muted small">{t("matrix.custom_hint")}</span>
              <span class="ep-spacer" />
              <Show when={editing()}>
                <Button variant="quiet" onClick={() => (setEditing(null), setDraft(""))}>
                  {t("common.cancel")}
                </Button>
              </Show>
              <Button type="submit" class="matrix-add" variant="primary" icon={editing() ? "check" : "plus"} disabled={asked(draft()).length === 0}>
                {editing() ? t("matrix.save_question") : canExplain("reading") ? t("matrix.ask_all", { n: props.papers.length }) : t("matrix.add_column")}
              </Button>
            </div>
          </form>
          <div class="matrix-columns">
            <For each={KIND_GROUPS}>
              {(g) => (
                <fieldset>
                  <legend class="muted small">{t(`matrix.group.${g.id}`)}</legend>
                  <For each={g.kinds}>
                    {(k) => (
                      <label class="matrix-chip" data-on={has(k) ? "" : undefined}>
                        <input type="checkbox" checked={has(k)} onChange={() => toggle(k)} />
                        <Icon name={has(k) ? "check" : "plus"} size={12} />
                        {t(`matrix.kind.${k}` as MessageKey)}
                      </label>
                    )}
                  </For>
                </fieldset>
              )}
            </For>
          </div>
        </section>
      </Show>
      <div class="matrix-scroll" ref={scroll}>
        <Show
          when={columns().length > 0}
          fallback={
            <div class="matrix-none muted">
              <Icon name="table" size={32} />
              <p>{t("matrix.no_columns")}</p>
            </div>
          }
        >
          <table class="matrix-table" classList={{ "no-quotes": !quotes() }}>
            <thead>
              <tr>
                <th class="matrix-corner">{t("matrix.paper")}</th>
                <For each={columns()}>
                  {(c, i) => (
                    <th scope="col" data-column={columnKey(c)}>
                      <div class="matrix-question">
                        <span dir="auto">{name(c)}</span>
                        <IconButton size="sm" icon="ellipsis" label={t("matrix.column_menu")} aria-haspopup="menu" onClick={(e) => columnMenu(c, i(), e.currentTarget.getBoundingClientRect())} />
                      </div>
                    </th>
                  )}
                </For>
              </tr>
            </thead>
            <tbody>
              <For each={props.papers}>
                {(p) => (
                  <tr>
                    <th scope="row" data-paper={p.id}>
                      <button type="button" class="matrix-paper" dir="auto" data-tip={t("matrix.open_paper")} onClick={() => props.onOpenAt(p, 1, 0)}>
                        {titleOf(p)}
                      </button>
                      <Show when={p.authors?.[0]}>{(a) => <span class="muted small">{(p.authors?.length ?? 0) > 1 ? t("matrix.and_others", { name: a() }) : a()}</span>}</Show>
                    </th>
                    <For each={columns()}>
                      {(c) => {
                        const key = cellKey(p.id, c);
                        const busy = (): boolean => making().has(key);
                        const cell = (): Cell | undefined => (busy() ? undefined : cells().get(key));
                        const broken = (): boolean => !busy() && failed().has(key);
                        const one = { paper: p.id, column: c };
                        return (
                          <td class="matrix-cell" data-status={busy() ? "making" : broken() ? "failed" : (cell()?.status ?? "empty")} aria-busy={busy()}>
                            <Show when={busy()}>
                              <span class="matrix-wait" role="img" aria-label={t("matrix.reading")} />
                            </Show>
                            <Show when={broken()}>
                              <span class="muted">{t("matrix.failed")}</span>{" "}
                              <Button disabled={filling()} onClick={() => again(one)}>
                                {t("matrix.try_again")}
                              </Button>
                            </Show>
                            <Show when={!broken() && cell()}>{(x) => <Answer cell={x()} open={(n) => props.onOpenAt(p, n, 0)} />}</Show>
                            <Show when={cell() && !broken() && canExplain("reading")}>
                              <IconButton size="sm" class="matrix-again" icon="refresh" label={t("matrix.make_again")} disabled={filling()} onClick={() => again(one)} />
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
          <p class="muted small matrix-facts">{t("matrix.facts")}</p>
        </Show>
      </div>
    </div>
  );
}

/** What a paper says to a question, and the words it rests on. */
function Answer(props: { cell: Cell; open: (page: number) => void }): JSX.Element {
  const rests = (): { quote: string; page?: number | null }[] => [...(props.cell.quote ? [{ quote: props.cell.quote, page: props.cell.page }] : []), ...(props.cell.names ? [props.cell.names] : [])];
  return (
    <>
      <Show when={props.cell.status !== "stated"}>
        <span class="matrix-says">{t(unproven(props.cell))} </span>
      </Show>
      <Show when={props.cell.value}>
        <span class="matrix-value" dir="auto">
          {props.cell.value}
        </span>
      </Show>
      <For each={rests()}>
        {(q) => {
          const [whole, setWhole] = createSignal(false);
          return (
            <div class="matrix-rests">
              <Show when={q.page}>{(n) => <PlaceChip page={n()} tip={t("matrix.open_page")} onClick={() => props.open(n())} />}</Show>
              <q dir="auto" classList={{ whole: whole() }} onClick={() => setWhole(!whole())}>
                {q.quote}
              </q>
            </div>
          );
        }}
      </For>
    </>
  );
}
