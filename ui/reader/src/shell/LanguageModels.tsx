// Settings → AI model (docs/design/plan-0.3.1.md, *The main AI page*): where AI runs, the models of
// that mode, one model for each kind of work, and, folded away, everything else.

import type { LlmModels, LlmRuns } from "@quodpaper/bindings";
import { Button, t } from "@quodpaper/kit";
import { type JSX, Show, createSignal, onMount } from "solid-js";

import { chooseModels, followRuntime, languageModels, runtimeStatus, searchModels, useConnected } from "../assistant/explain";
import { DownloadList } from "../downloads/Downloads";
import { network, setNetwork } from "../references/state";
import { ConnectService, unfinished } from "./ConnectService";
import { GraphicsCard, LocalFiles } from "./LocalFiles";
import { LocalWarning } from "./LocalWarning";
import { createEditing, type Editing, ModeCards, ModelCards, OneModel } from "./Models";
import { AddServer, ServerList } from "./Servers";
import { setGuideOpen, setSetupAt } from "./settings-page";
import { LIMITS, localModels, modelsOf } from "./where-models";
import { PaperLimit, WorkTiles } from "./Work";

/** `onLeave` closes Settings, for what opens in its place. */
export function LanguageModels(p: { onLeave: () => void }): JSX.Element {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** Run one change; the page shows its result, and the person sees that something happens. */
  const run = async (f: () => Promise<unknown>): Promise<void> => {
    setError(null);
    setBusy(true);
    try {
      await f();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setBusy(false);
    }
  };
  onMount(() => void run(searchModels));
  onMount(followRuntime);

  /** Without the service that is being connected: it has not answered yet. */
  const all = (): LlmModels | null => {
    const m = languageModels();
    return m && unfinished() ? { ...m, servers: (m.servers ?? []).filter((s) => s.id !== unfinished()) } : m;
  };
  const runs = (): LlmRuns => all()?.runs ?? "local";
  const offered = () => modelsOf(all());
  const files = () => localModels(all());
  const choose = (i: Parameters<typeof chooseModels>[0]): void => void run(() => chooseModels(i));
  const [editing, setEditing] = createEditing();
  /** From the "!" of a kind of work: the card of its model opens, and the page goes to it. */
  const mend = (e: Editing): void => void setEditing(e);

  const [adding, setAdding] = createSignal(false);
  let page!: HTMLElement;
  const edit = (e: Editing | null): void => {
    setEditing(e);
    // The card is gone after *Remove*: the keys go to what is always there.
    if (!e) queueMicrotask(() => document.activeElement === document.body && page.querySelector<HTMLElement>("[data-add]")?.focus());
  };
  const added = (): void => {
    setAdding(false);
    page.querySelector<HTMLElement>("[data-add]")?.focus();
  };
  const download = (): void => {
    p.onLeave();
    setSetupAt("ai");
  };

  return (
    <section class="llm" ref={page}>
      <Show
        when={!adding()}
        fallback={
          <div class="ai-connect">
            <h3>{t("ai.add")}</h3>
            <ConnectService askWork apply={useConnected} onDownload={download} onClose={added} />
          </div>
        }
      >
        <ModeCards runs={runs()} disabled={busy()} onPick={(m) => choose({ runs: m })} />
        <Show when={runs() !== "local" && network().air_gapped}>
          <p class="muted">{t("chat.model_cut_off")}</p>
        </Show>
        <Show when={error()}>
          <p class="error" role="alert">{error()}</p>
        </Show>

        <Show when={all()}>
          <div class="ai-part">
            <div class="ai-head">
              <h3>
                {t("ai.models")} <span class="ai-count">{offered().length}</span>
              </h3>
              <Button variant="quiet" icon="circle-help" onClick={() => setGuideOpen("all")}>
                {t("guide.open")}
              </Button>
              <Button class="ai-add" data-add icon="plus" variant="primary" onClick={() => setAdding(true)}>
                {t("ai.add")}
              </Button>
            </div>
            <Show when={runs() === "local" && offered().length > 0}>
              <OneModel all={all()} disabled={busy()} onChoose={choose} />
            </Show>
            <Show
              when={offered().length > 0}
              fallback={
                <div class="ai-empty">
                  <strong>{t("ai.none")}</strong>
                  <span class="muted">{t(`ai.none.${runs()}`)}</span>
                </div>
              }
            >
              <ModelCards all={all()} disabled={busy()} onChat={(chat) => choose({ chat })} edit={editing()} onEdit={edit} />
              <Show when={files().length > 0 && runs() !== "api" && all()?.runtime.backend === "none"}>
                <p class="error">{t("settings.llm_no_runtime")}</p>
              </Show>
            </Show>
            <DownloadList title />
          </div>
          <Show when={offered().length > 0}>
            <WorkTiles all={all()} disabled={busy()} onChoose={(routes) => choose({ routes })} onMend={mend} />
          </Show>
        </Show>

        <details class="ai-more" data-more="more">
          <summary>
            <strong>{t("ai.more")}</strong>
            <span class="muted">{t("ai.more_note")}</span>
          </summary>
          <div class="ai-more-body">
            <PaperLimit limit={all()?.paper_limit ?? LIMITS.normal} own onChange={(n) => choose({ paper_limit: n })} />
            <p class="muted">{t("runs.kept_here")}</p>
            <label class="settings-row">
              <span>
                {t("runs.air_gap")}
                <span class="muted small block">{t("runs.air_gap_note")}</span>
              </span>
              <input type="checkbox" checked={network().air_gapped} onChange={(e) => void run(() => setNetwork({ air_gapped: e.currentTarget.checked }))} />
            </label>
            <Show when={(all()?.servers ?? []).length > 0}>
              <ServerList servers={all()?.servers ?? []} run={run} busy={busy()} />
            </Show>
            <AddServer run={run} busy={busy()} />
            <h3>{t("ai.local")}</h3>
            <Show when={runs() !== "api" && files().length > 0}>
              <LocalWarning />
            </Show>
            <LocalFiles all={all()} run={run} busy={busy()} />
            <GraphicsCard all={all()} status={runtimeStatus()} busy={busy()} onUse={(on) => choose({ use_gpu: on })} />
          </div>
        </details>
      </Show>
    </section>
  );
}
