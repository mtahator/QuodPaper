// Import from Zotero (plan C2): the running Zotero through its local API, or a copy of its data
// folder; collections chosen with check boxes; Zotero is never written.

import type { ZoteroImported, ZoteroLibrary, ZoteroStatus } from "@quodpaper/bindings";
import { Button, Dialog, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal, onMount } from "solid-js";

import { bus, pickFolder } from "../host";
import { tree } from "./zotero-tree";

export function ZoteroSheet(props: { onClose: () => void }): JSX.Element {
  const [status, setStatus] = createSignal<ZoteroStatus | null>(null);
  const [dataDir, setDataDir] = createSignal<string | null>(null);
  const [lib, setLib] = createSignal<ZoteroLibrary | null>(null);
  const [chosen, setChosen] = createSignal<Set<string>>(new Set());
  const [everything, setEverything] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [done, setDone] = createSignal<ZoteroImported | null>(null);
  const [failure, setFailure] = createSignal<string | null>(null);
  const [reading, setReading] = createSignal(false);
  const why = (e: unknown): string => (e instanceof Error ? e.message : String(e));

  const load = async (dir: string | null): Promise<void> => {
    setDataDir(dir);
    setLib(null);
    setDone(null);
    setFailure(null);
    setReading(true);
    try {
      setLib(await bus("workspace.zotero_library", { data_dir: dir }));
    } catch (e) {
      setFailure(why(e));
    } finally {
      setReading(false);
    }
  };
  const look = async (): Promise<void> => {
    setStatus(null);
    try {
      const s = await bus("workspace.zotero_status", null);
      setStatus(s);
      if (s.api === "on") await load(null);
      else if (s.data_dir && s.api === "not_running") await load(s.data_dir);
    } catch (e) {
      setFailure(why(e));
    }
  };
  onMount(() => void look());

  const pick = async (): Promise<void> => {
    const dir = await pickFolder(t("zotero.pick_folder"));
    if (dir) await load(dir);
  };
  const toggle = (key: string, on: boolean): void => {
    const next = new Set(chosen());
    if (on) next.add(key);
    else next.delete(key);
    setChosen(next);
  };
  const run = async (): Promise<void> => {
    setBusy(true);
    setFailure(null);
    try {
      const r = await bus("workspace.zotero_import", { data_dir: dataDir(), collections: everything() ? [] : [...chosen()] });
      setDone(r);
    } catch (e) {
      setFailure(why(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t("zotero.title")}
      size="lg"
      onCancel={props.onClose}
      actions={
        <>
          <Button onClick={props.onClose}>{t("common.close")}</Button>
          <Button variant="primary" icon="file-down" disabled={!lib() || busy() || (!everything() && chosen().size === 0)} onClick={() => void run()}>
            {busy() ? t("zotero.importing") : t("zotero.do_import")}
          </Button>
        </>
      }
    >
      <div class="zotero-sheet">
        <Show when={status()} fallback={<p class="muted">{t("zotero.checking")}</p>}>
          {(s) => (
            <p class="zotero-status">
              {s().api === "on" ? t("zotero.on") : s().api === "off" ? t("zotero.off") : t("zotero.not_running")}
              <Show when={s().better_bibtex}> {t("zotero.bbt")}</Show>
            </p>
          )}
        </Show>
        <div class="row zotero-source">
          <Show when={dataDir()}>{(d) => <span class="muted small grow">{t("zotero.folder", { path: d() })}</span>}</Show>
          <Button variant="quiet" icon="folder" onClick={() => void pick()}>
            {t("zotero.pick_folder")}
          </Button>
          <Show when={dataDir() && status()?.api === "on"}>
            <Button variant="quiet" onClick={() => void load(null)}>
              {t("zotero.use_running")}
            </Button>
          </Show>
          <Show when={!lib() && status() && !reading()}>
            <Button variant="quiet" onClick={() => void look()}>
              {t("zotero.retry")}
            </Button>
          </Show>
        </div>
        <Show when={reading()}>
          <p class="muted">{t("zotero.reading")}</p>
        </Show>
        <Show when={failure()}>{(f) => <p class="error small">{t("zotero.failed", { reason: f() })}</p>}</Show>
        <Show when={lib()}>
          {(l) => (
            <ul class="zotero-collections" aria-label={t("zotero.title")}>
              <li>
                <label>
                  <input type="checkbox" checked={everything()} onChange={(e) => setEverything(e.currentTarget.checked)} />
                  {t("zotero.everything", { n: String(l().items.length) })}
                </label>
              </li>
              <For each={tree(l().collections)}>
                {(row) => (
                  <li style={{ "padding-left": `${row.depth * 1.25 + 1.25}rem` }}>
                    <label>
                      <input type="checkbox" disabled={everything()} checked={everything() || chosen().has(row.c.key)} onChange={(e) => toggle(row.c.key, e.currentTarget.checked)} />
                      {row.c.name} <span class="muted small">{t("zotero.items", { n: String(row.c.items) })}</span>
                    </label>
                  </li>
                )}
              </For>
            </ul>
          )}
        </Show>
        <Show when={done()}>{(d) => <p class="zotero-done">{t("zotero.done", { added: String(d().added), already: String(d().already), updated: String(d().updated), without: String(d().without_pdf) })}</p>}</Show>
        <p class="muted small">{t("zotero.read_only")}</p>
      </div>
    </Dialog>
  );
}
