// A table as cells (P1.M4.TAB.2): sortable by any column, numbers right-aligned; copy or save as
// CSV, TSV, Markdown, LaTeX or pandas code (plan C6). Merged headings span their columns; a
// standard error stays under its coefficient when sorting; notes are shown under the table; a
// cell whose text is not found on the page is marked. Asking it (P1.M5.UND.6; design language §17.13): the answer is worked out by code from the
// cells, which are marked; a click on the answer goes to its cell.

import { type BlobRef, type Cell, type DocObject, type Table, type TableAnswer } from "@quodpaper/bindings";
import { Button, Icon, IconButton, Skeleton, openMenu, showToast, t } from "@quodpaper/kit";
import { save } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { For, type JSX, Show, createMemo, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { aiMissing, canExplain } from "../assistant/explain";
import { bus, cancelCall } from "../host";
import { createCall, needsModel } from "../shell/engine-call";
import { NoModel, why } from "../shell/NoModel";
import { EXTENSION, TABLE_FORMATS, type TableFormat, exportTable } from "./table-export";
import { copyText } from "../text/copy";

/** A row with its place in the table, kept through sorting. */
interface Row {
  row: Cell[];
  r: number;
  /** A standard-error row under a coefficient. */
  error?: boolean;
}

export function TableView(props: { file: BlobRef; object: DocObject; ask?: boolean; onClose: () => void }): JSX.Element {
  let scroll: HTMLDivElement | undefined;
  let box!: HTMLDivElement;
  let input: HTMLInputElement | undefined;
  const object = (): { page: number; id: string } => ({ page: props.object.rect.page, id: props.object.id });
  const [table] = createResource(() => bus("document.table", { file: props.file, object: object() }).catch((e: unknown) => ({ error: String((e as Error).message ?? e) })));
  const [sort, setSort] = createSignal<{ col: number; dir: 1 | -1 } | null>(null);
  const t0 = (): Table | null => {
    const v = table();
    return v && "rows" in v ? v : null;
  };
  const heads = (tb: Table): number => Math.max(1, tb.header_rows);
  const body = createMemo<Row[]>(() => {
    const tb = t0();
    if (!tb) return [];
    const rows: Row[] = tb.rows.map((row, r) => ({ row, r, error: tb.kinds?.[r] === "error" })).slice(heads(tb));
    const s = sort();
    if (!s) return rows;
    // Sort groups: a row with the error rows under it.
    const groups: Row[][] = [];
    for (const x of rows) {
      const last = groups.at(-1);
      if (x.error && last) last.push(x);
      else groups.push([x]);
    }
    return groups
      .sort((ga, gb) => {
        const x = ga[0]?.row[s.col];
        const y = gb[0]?.row[s.col];
        const c = x?.value != null && y?.value != null ? x.value - y.value : (x?.text ?? "").localeCompare(y?.text ?? "");
        return c * s.dir;
      })
      .flat();
  });

  // ---- asking ----
  const [question, setQuestion] = createSignal("");
  const call = createCall(cancelCall);
  const [answer, setAnswer] = createSignal<TableAnswer | null>(null);
  const roles = createMemo(() => {
    const m = new Map<string, "answer" | "used">();
    for (const c of answer()?.cells ?? []) m.set(`${c.row}:${c.col}`, c.role);
    return m;
  });
  const ask = async (): Promise<void> => {
    const q = question().trim();
    if (!q || call.busy()) return;
    setAnswer(null);
    const r = await call.run((id) => bus("understanding.table_answer", { file: props.file, object: object(), question: q }, { id }));
    if (!r?.ok) return;
    setAnswer(r.value);
    show(r.value);
  };
  /** Bring the answer's cell into view. */
  const show = (a: TableAnswer): void => {
    const c = a.cells.find((x) => x.role === "answer") ?? a.cells[0];
    if (c) scroll?.querySelector(`[data-cell="${c.row}:${c.col}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  };
  const says = (a: TableAnswer): string => a.text || t(`table.reason.${a.reason ?? "not_in_table"}`);

  onMount(() => {
    (props.ask && input ? input : box).focus();
    onCleanup(call.stop);
  });

  const as = (format: TableFormat): string => {
    const tb = t0();
    return tb ? exportTable({ rows: tb.rows.map((r) => r.map((c) => ({ text: c.text, value: c.value ?? null, span: c.span ?? 1 }))), header_rows: tb.header_rows, notes: tb.notes ?? [] }, format) : "";
  };
  const [format, setFormat] = createSignal<TableFormat>("csv");
  const copyAs = (f: TableFormat): void => {
    setFormat(f);
    copyText(as(f), t("table.copied_as", { format: t(`table.format.${f}`) }));
  };
  const saveAs = async (f: TableFormat): Promise<void> => {
    const tb = t0();
    if (!tb) return;
    setFormat(f);
    const ext = EXTENSION[f];
    const path = await save({ title: t("table.save_as", { format: t(`table.format.${f}`) }), defaultPath: `${(props.object.label ?? "table").replace(/\s+/g, "-")}.${ext}`, filters: [{ name: t(`table.format.${f}`), extensions: [ext] }] });
    if (!path) return;
    await invoke("save_text_file", { path, contents: as(f) });
    showToast(t("intel.saved_csv"));
  };
  const formats = (at: DOMRect, saving: boolean): void =>
    openMenu(
      saving ? t("table.save") : t("table.formats"),
      TABLE_FORMATS.map((f) => ({
        label: saving ? t("table.save_as", { format: t(`table.format.${f}`) }) : t("table.copy_as", { format: t(`table.format.${f}`) }),
        run: () => (saving ? void saveAs(f).catch((e: unknown) => showToast(String(e))) : copyAs(f)),
      })),
      at,
    );
  const cell = (c: Cell, r: number, ci: number): { "data-cell": string; "data-role"?: string; "aria-label"?: string } => {
    const role = roles().get(`${r}:${ci}`);
    return { "data-cell": `${r}:${ci}`, ...(role ? { "data-role": role, "aria-label": `${c.text} (${t(`table.role.${role}`)})` } : {}) };
  };
  return (
    <div class="ep-scrim" onPointerDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="table-view" role="dialog" aria-label={props.object.label ?? t("intel.table")} ref={box} tabIndex={-1} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), call.busy() ? call.stop() : props.onClose())}>
        <header class="row">
          <Icon name="table" size={16} />
          <strong>{props.object.label ?? t("intel.table")}</strong>
          <span class="ep-spacer" />
          <Button icon="copy" disabled={!t0()} onClick={() => copyAs(format())}>
            {t("table.copy_as", { format: t(`table.format.${format()}`) })}
          </Button>
          <IconButton
            icon="chevron-down"
            label={t("table.formats")}
            disabled={!t0()}
            onClick={(e) => formats(e.currentTarget.getBoundingClientRect(), false)}
          />
          <Button
            icon="file-down"
            disabled={!t0()}
            onClick={(e) => formats(e.currentTarget.getBoundingClientRect(), true)}
          >
            {t("table.save")}
          </Button>
          <IconButton icon="x" label={t("common.close")} shortcut="Esc" onClick={props.onClose} />
        </header>
        <Show when={aiMissing("reading")}>
          <NoModel leave={props.onClose} />
        </Show>
        <Show when={canExplain("reading")}>
          <form
            class="table-ask"
            onSubmit={(e) => {
              e.preventDefault();
              void ask();
            }}
          >
            <Icon name="sparkles" size={16} />
            <input class="ep-input" type="text" ref={input} value={question()} aria-label={t("table.ask")} placeholder={t("table.ask_placeholder")} onInput={(e) => setQuestion(e.currentTarget.value)} />
            <Show when={call.busy()} fallback={<Button type="submit" disabled={!question().trim() || !t0()}>{t("table.ask")}</Button>}>
              <Button icon="x" onClick={call.stop}>
                {t("explain.stop")}
              </Button>
            </Show>
          </form>
          <div class="table-said" role="status">
            <Show when={call.busy()}>
              <span class="spinner" aria-hidden="true" />
              <span class="muted">{t("table.looking")}</span>
            </Show>
            <Show when={answer()}>
              {(a) => (
                <div class="table-says">
                  <Show when={a().cells.length > 0} fallback={<span class="table-words">{says(a())}</span>}>
                    <button type="button" class="table-answer" data-tip={t("table.show_cell")} onClick={() => show(a())}>
                      {says(a())}
                    </button>
                  </Show>
                  <Show when={a().status === "read"}>
                    <span class="muted table-how">{t(a().cells.length > 0 ? "table.read_cells" : "table.read")}</span>
                  </Show>
                </div>
              )}
            </Show>
            <Show when={call.error()}>
              {(f) => (
                <Show when={needsModel(f().kind)} fallback={<span>{why(f())}</span>}>
                  <NoModel leave={props.onClose} />
                </Show>
              )}
            </Show>
          </div>
        </Show>
        <Show when={table()} fallback={<Skeleton lines={6} />}>
          <Show when={t0()} fallback={<p class="muted">{(table() as { error: string }).error}</p>}>
            {(tb) => (
              <div class="table-scroll" ref={scroll}>
                <table class="data-table">
                  <thead>
                    <For each={tb().rows.slice(0, heads(tb()))}>
                      {(row, ri) => (
                        <tr>
                          <For each={row}>
                            {(c, ci) => (
                              <Show when={(c.span ?? 1) > 0}>
                              <th colSpan={c.span ?? 1} classList={{ merged: (c.span ?? 1) > 1, unchecked: c.found === false }} title={c.found === false ? t("table.unchecked") : undefined} {...cell(c, ri(), ci())}>
                                <Show when={ri() === heads(tb()) - 1} fallback={c.text}>
                                  <button
                                    type="button"
                                    class="sort"
                                    aria-label={`${t("intel.sort_by")} ${c.text}`}
                                    onClick={() => setSort((s) => (s && s.col === ci() ? (s.dir === 1 ? { col: ci(), dir: -1 } : null) : { col: ci(), dir: 1 }))}
                                  >
                                    {c.text}
                                    <Show when={sort()?.col === ci()}>
                                      <Icon name={sort()?.dir === 1 ? "chevron-down" : "chevron-right"} size={12} />
                                    </Show>
                                  </button>
                                </Show>
                              </th>
                              </Show>
                            )}
                          </For>
                        </tr>
                      )}
                    </For>
                  </thead>
                  <tbody>
                    <For each={body()}>
                      {(x) => (
                        <tr classList={{ "error-row": !!x.error, "statistic-row": tb().kinds?.[x.r] === "statistic" }}>
                          <For each={x.row}>
                            {(c, ci) => (
                              <td classList={{ num: c.value != null || !!x.error, unchecked: c.found === false }} title={c.found === false ? t("table.unchecked") : undefined} {...cell(c, x.r, ci())}>
                                {c.text}
                              </td>
                            )}
                          </For>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
                <Show when={(tb().notes ?? []).length > 0}>
                  <div class="table-notes">
                    <For each={tb().notes ?? []}>{(n) => <p>{n}</p>}</For>
                  </div>
                </Show>
                <Show when={tb().rows.some((r) => r.some((c) => c.found === false))}>
                  <p class="muted table-unchecked-note">
                    <Icon name="circle-alert" size={12} /> {t("table.unchecked_note")}
                  </p>
                </Show>
              </div>
            )}
          </Show>
        </Show>
      </div>
    </div>
  );
}
