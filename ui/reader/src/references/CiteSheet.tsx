// The Cite sheet (plan C1): a paper or a reference in one of seven styles, copied with its italics,
// or saved as a reference file. The citations are made by the Publishing engine.

import type { Entry, Format, Source, Style } from "@quodpaper/bindings";
import { AS_TEXT, Button, Dialog, type MessageKey, copyTextLater, writeRich, kept, oneOf, openMenu, showToast, t } from "@quodpaper/kit";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { For, type JSX, Show, createEffect, createSignal, on } from "solid-js";

import { bus, cancelCall } from "../host";
import { createCall } from "../shell/engine-call";
import { FORMATS, STYLES, fileName, runs } from "./cite";
import { copying } from "../text/copy";

const STYLE = kept<Style>("ep.cite.style", "apa", oneOf(STYLES), AS_TEXT);

export function CiteSheet(props: { title: string; sources: Source[]; onClose: () => void }): JSX.Element {
  const [style, setStyle] = createSignal<Style>(STYLE.read());
  const [entries, setEntries] = createSignal<Entry[] | null>(null);
  const [failure, setFailure] = createSignal<string | null>(null);
  const why = (e: unknown): string => (e instanceof Error ? e.message : String(e));

  // The entries of the style chosen last: a late answer of an earlier one is dropped.
  const call = createCall(cancelCall);
  createEffect(
    on(style, (s) => {
      STYLE.write(s);
      setFailure(null);
      void call
        .run((id) => bus("publishing.cite", { sources: props.sources, style: s }, { id }))
        .then((r) => {
          if (r) r.ok ? setEntries(r.value.entries) : setFailure(r.failure.message);
        });
    }),
  );

  /** What no entry should be without, once each. */
  const missing = (): string[] => [...new Set((entries() ?? []).flatMap((e) => e.missing ?? []))].map((d) => t(`cite.missing.${d}` as MessageKey));

  const copy = async (): Promise<void> => {
    const list = entries() ?? [];
    const text = list.map((e) => e.text).join("\n");
    const html = list.map((e) => `<p>${e.html}</p>`).join("");
    copying(() => writeRich(text, html), t("cite.copied"));
  };
  const copyBibtex = async (): Promise<void> => {
    try {
      await copyTextLater(bus("publishing.export", { sources: props.sources, format: "bibtex" }).then((e) => e.text));
      showToast(t("cite.copied"));
    } catch (e) {
      setFailure(why(e));
    }
  };
  const saveAs = async (format: Format): Promise<void> => {
    try {
      const e = await bus("publishing.export", { sources: props.sources, format });
      const path = await save({ title: t("cite.save"), defaultPath: fileName(props.title, e.extension), filters: [{ name: t(`cite.format.${format}` as MessageKey), extensions: [e.extension] }] });
      if (!path) return;
      await invoke("save_text_file", { path, contents: e.text });
      showToast(t("cite.saved"));
    } catch (e) {
      setFailure(why(e));
    }
  };
  const saveMenu = (at: DOMRect): void =>
    openMenu(
      t("cite.save"),
      FORMATS.map((f) => ({ label: t(`cite.format.${f}` as MessageKey), icon: "file-down" as const, run: () => void saveAs(f) })),
      at,
    );

  return (
    <Dialog
      title={t("cite.of", { title: props.title })}
      onCancel={props.onClose}
      actions={
        <>
          <Button icon="file-down" onClick={(e) => saveMenu(e.currentTarget.getBoundingClientRect())}>
            {t("cite.save")}
          </Button>
          <Button onClick={() => void copyBibtex()}>{t("cite.copy_bibtex")}</Button>
          <Button variant="primary" icon="copy" disabled={!entries()?.length} onClick={() => void copy()}>
            {t("cite.copy")}
          </Button>
        </>
      }
    >
      <label class="cite-style">
        <span>{t("cite.style")}</span>
        <select class="ep-select" value={style()} onChange={(e) => setStyle(e.currentTarget.value as Style)} data-autofocus>
          <For each={STYLES}>{(s) => <option value={s}>{t(`cite.style.${s}` as MessageKey)}</option>}</For>
        </select>
      </label>
      <Show when={failure()}>{(f) => <p class="error small">{t("cite.failed", { reason: f() })}</p>}</Show>
      <div class="cite-entries" aria-live="polite">
        <For each={entries() ?? []}>
          {(e) => (
            <p class="cite-entry" dir="auto">
              <For each={runs(e.html)}>{(r) => (r.italic || r.bold ? <span style={{ "font-style": r.italic ? "italic" : undefined, "font-weight": r.bold ? "bold" : undefined }}>{r.text}</span> : r.text)}</For>
            </p>
          )}
        </For>
      </div>
      <Show when={missing().length > 0}>
        <p class="cite-missing muted small">{t("cite.missing", { what: missing().join(", ") })}</p>
      </Show>
    </Dialog>
  );
}
