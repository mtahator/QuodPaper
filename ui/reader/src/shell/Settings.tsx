// Settings (guideline §2, design §17.19): pages, one subject each — appearance, the assistant,
// the language model and the graphics card, the page models, sources, knowledge packs. Every page stays in the
// document (hidden when not shown), so a setting is found wherever it is looked for.

import type { ModelInfo } from "@quodpaper/bindings";
import { Button, Dialog, Icon, type MessageKey, PAPERS, type PaperChoice, type SendKey, TEXT_SIZES, THEMES, type TextSize, type Theme, density, paperChoice, sendKey, setDensity, setPaper, setSendKey, setTextSize, setTheme, t, textSize, theme } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal, onMount } from "solid-js";

import { type ChatMode, mode, setMode } from "../assistant/chat";
import { setUnderstandOn, understandOn } from "../assistant/understand";
import { checkLinksOn, setCheckLinksOn } from "../intel/review";

import { DownloadList } from "../downloads/Downloads";
import { downloads, fetchModel } from "../downloads/state";
import { models, refreshModels, removeModel } from "../intel/state";
import { KnowledgePacks } from "../connections/KnowledgePacks";
import { ScholarlySources } from "../references/ScholarlySources";
import { LanguageModels } from "./LanguageModels";

/** The models a person thinks of: one row per model, its files together (size summed,
 *  present only when every file is). */
const shown = (ms: ModelInfo[]): ModelInfo[] =>
  ms
    .filter((m) => m.id === m.group)
    .map((m) => {
      const files = ms.filter((f) => f.group === m.group);
      return { ...m, size: files.reduce((a, f) => a + f.size, 0), present: files.every((f) => f.present), problem: files.find((f) => f.problem)?.problem };
    });

export type Page = "appearance" | "assistant" | "llm" | "models" | "sources" | "packs";
const PAGES: readonly (readonly [Page, Parameters<typeof Icon>[0]["name"]])[] = [
  ["appearance", "sun-moon"],
  ["assistant", "bot-message-square"],
  ["llm", "cpu"],
  ["models", "scan-text"],
  ["sources", "globe"],
  ["packs", "book-open"],
];
let lastPage: Page = "appearance";
/** Open Settings at a page next time (the chat's model menu opens Language model). */
export function setSettingsPage(p: Page): void {
  lastPage = p;
}

export function Settings(props: { onClose: () => void }): JSX.Element {
  const [page, setPageSignal] = createSignal<Page>(lastPage);
  const setPage = (p: Page): void => {
    lastPage = p;
    setPageSignal(p);
  };
  const onNavKey = (e: KeyboardEvent): void => {
    const by = e.key === "ArrowDown" || e.key === "ArrowRight" ? 1 : e.key === "ArrowUp" || e.key === "ArrowLeft" ? -1 : 0;
    if (!by) return;
    e.preventDefault();
    const i = PAGES.findIndex(([p]) => p === page());
    const next = PAGES[(i + by + PAGES.length) % PAGES.length]?.[0] ?? "appearance";
    setPage(next);
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-page="${next}"]`)?.focus();
  };
  // Whether a model works is known once a page needed it.
  onMount(() => void refreshModels());
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const mb = (n: number): number => Math.max(1, Math.round(n / 1e6));

  /** Its download is in the list above, with its own buttons. */
  const inList = (id: string): boolean => downloads().some((d) => d.id === id && d.state !== "done");
  const remove = async (id: string): Promise<void> => {
    setError(null);
    setBusy(id);
    try {
      await removeModel(id);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <Dialog size="lg" title={t("settings.title")} onCancel={props.onClose} actions={<Button onClick={props.onClose}>{t("common.close")}</Button>}>
      <div class="settings">
        <div class="settings-nav" role="tablist" aria-label={t("settings.title")} aria-orientation="vertical" onKeyDown={onNavKey}>
          <For each={PAGES}>
            {([p, icon]) => (
              <button type="button" role="tab" class="settings-tab" data-page={p} aria-selected={page() === p} tabIndex={page() === p ? 0 : -1} onClick={() => setPage(p)}>
                <Icon name={icon} size={16} />
                <span>{t(`settings.page.${p}` as MessageKey)}</span>
              </button>
            )}
          </For>
        </div>
        <div class="settings-pages">
          <div class="settings-page" role="tabpanel" hidden={page() !== "appearance"}>
            <p class="muted settings-about">{t("settings.about.appearance")}</p>
            <section>
              <h3>{t("settings.appearance")}</h3>
              <Choice label={t("settings.app_theme")} value={theme()} options={THEMES.map((th) => [th, t(`theme.${th}`)] as const)} onChange={(v) => setTheme(v as Theme)} />
              <Choice
                label={t("settings.paper")}
                value={paperChoice()}
                options={[["auto", t("paper.auto")] as const, ...PAPERS.map((p) => [p, t(`paper.${p}`)] as const)]}
                onChange={(v) => setPaper(v as PaperChoice)}
              />
              <Choice label={t("settings.text_size")} value={String(textSize())} options={TEXT_SIZES.map((n) => [String(n), `${n} %`] as const)} onChange={(v) => setTextSize(Number(v) as TextSize)} />
              <label class="settings-row">
                <span>{t("settings.compact")}</span>
                <input type="checkbox" checked={density() === "compact"} onChange={(e) => setDensity(e.currentTarget.checked ? "compact" : "comfortable")} />
              </label>
            </section>
          </div>
          <div class="settings-page" role="tabpanel" hidden={page() !== "assistant"}>
            <p class="muted settings-about">{t("settings.about.assistant")}</p>
            <section>
              <h3>{t("settings.assistant")}</h3>
              <Choice
                label={t("settings.send_with")}
                value={sendKey()}
                options={[["enter", t("settings.send_enter")] as const, ["ctrl-enter", t("settings.send_ctrl_enter")] as const]}
                onChange={(v) => setSendKey(v as SendKey)}
              />
              <Choice
                label={t("settings.answer_from")}
                value={mode()}
                options={[["facts", t("chat.mode_facts")] as const, ["understanding", t("chat.mode_understanding")] as const, ["quick_read", t("chat.mode_quick")] as const]}
                onChange={(v) => setMode(v as ChatMode)}
              />
              <label class="settings-row">
                <span>{t("brain.setting")}</span>
                <input type="checkbox" checked={understandOn()} onChange={(e) => setUnderstandOn(e.currentTarget.checked)} />
              </label>
              <label class="settings-row">
                <span>{t("links.setting")}</span>
                <input type="checkbox" checked={checkLinksOn()} onChange={(e) => setCheckLinksOn(e.currentTarget.checked)} />
              </label>
            </section>
          </div>
          <div class="settings-page" role="tabpanel" hidden={page() !== "llm"}>
            <p class="muted settings-about">{t("settings.about.llm")}</p>
            <LanguageModels />
          </div>
          <div class="settings-page" role="tabpanel" hidden={page() !== "models"}>
            <p class="muted settings-about">{t("settings.about.models")}</p>
            <DownloadList title />
            <section>
              <h3>{t("settings.models")}</h3>
              <p class="muted">{t("settings.models_note")}</p>
              <ul class="model-list">
                <For each={shown(models())}>
                  {(m) => (
                    <li class="model-row">
                      <Icon name={m.present && !m.problem ? "circle-check" : "circle"} size={16} />
                      <div class="model-text">
                        <strong>{t(`model.${m.id}` as MessageKey)}</strong>
                        <span class="muted">
                          {m.purpose} · {mb(m.size)} MB · {m.licence}
                        </span>
                        <Show when={m.problem}>{(why) => <span class="error">{t("settings.model_problem", { why: why() })}</span>}</Show>
                      </div>
                      <Show
                        when={!m.bundled}
                        fallback={<span class="muted model-state">{t("settings.model_included")}</span>}
                      >
                        <Show
                          when={m.present}
                          fallback={
                            <Show when={!inList(m.id)}>
                              <Button icon="file-down" onClick={() => void fetchModel(m.id)}>
                                {t("intel.download", { mb: mb(m.size) })}
                              </Button>
                            </Show>
                          }
                        >
                          <Button icon="trash" disabled={busy() === m.id} onClick={() => void remove(m.id)}>
                            {t("settings.model_remove")}
                          </Button>
                        </Show>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
              <Show when={error()}>
                <p class="error">{error()}</p>
              </Show>
            </section>
          </div>
          <div class="settings-page" role="tabpanel" hidden={page() !== "sources"}>
            <p class="muted settings-about">{t("settings.about.sources")}</p>
            <ScholarlySources />
          </div>
          <div class="settings-page" role="tabpanel" hidden={page() !== "packs"}>
            <p class="muted settings-about">{t("settings.about.packs")}</p>
            <KnowledgePacks />
          </div>
        </div>
      </div>
    </Dialog>
  );
}

/** A labelled choice, one row of Settings. */
export function Choice(props: { label: string; value: string; options: readonly (readonly [string, string])[]; onChange: (v: string) => void }): JSX.Element {
  return (
    <label class="settings-row">
      <span>{props.label}</span>
      <select class="ep-input" value={props.value} onChange={(e) => props.onChange(e.currentTarget.value)}>
        <For each={props.options}>{([v, label]) => <option value={v}>{label}</option>}</For>
      </select>
    </label>
  );
}
