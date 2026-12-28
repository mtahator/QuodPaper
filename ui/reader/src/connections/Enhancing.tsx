// Correcting equations by itself, behind the connections (ADR-020; docs/design/plan-0.3.1.md, phase
// 2b). The engine does the work and says how far it is; here the person is asked once, sees it
// move, and can stop it. Nothing is sent before the yes.

import type { Enhancing } from "@quodpaper/bindings";
import { Button, showToast, t } from "@quodpaper/kit";
import { type JSX, Match, Show, Switch, createSignal } from "solid-js";

import { chooseModels, languageModels } from "../assistant/explain";
import { bus, onBusEvent } from "../host";
import { tokens } from "../shell/where-models";

const [now, setNow] = createSignal<Enhancing | null>(null);

/** Called once, when the window is there. */
export async function startEnhancing(): Promise<void> {
  await onBusEvent("connections.enhancing", (e) => setNow(e.data as Enhancing));
  setNow(await bus("connections.enhancing", null));
}

const allow = (yes: boolean): void => {
  void chooseModels({ enhance: yes }).catch((e: unknown) => showToast(String((e as Error).message ?? e)));
};
const equations = (n: number): string => (n === 1 ? t("enhance.n_one") : t("enhance.n", { n }));
const papers = (n: number): string => (n === 1 ? t("map.n_papers_one") : t("map.n_papers", { n }));

/** On the map: the question, how far it is, or what came of it. */
export function EnhancingCard(): JSX.Element {
  return (
    <Show when={now()}>
      {(e) => (
        <Switch>
          <Match when={e().state === "ask"}>
            <section class="enhance-card" data-state="ask" aria-label={t("enhance.title")}>
              <strong>{t("enhance.title")}</strong>
              <p>{t("enhance.why", { equations: equations(e().equations), papers: papers(e().papers) })}</p>
              <p class="muted">
                {e().here ? t("enhance.here", { model: e().model }) : t("enhance.sent", { model: e().model, service: e().service, n: tokens(e().tokens) })}
                <Show when={!e().here && e().limit > 0}> {t("enhance.limit", { n: tokens(e().limit) })}</Show>
                <Show when={e().to_be_tried}> {t("enhance.tried_first")}</Show>
              </p>
              <p class="muted">{t("enhance.later")}</p>
              <div class="row">
                <Button variant="primary" onClick={() => allow(true)}>
                  {t("enhance.yes")}
                </Button>
                <Button onClick={() => allow(false)}>{t("enhance.no")}</Button>
              </div>
            </section>
          </Match>
          <Match when={e().state === "working"}>
            <section class="enhance-card" data-state="working" aria-label={t("enhance.title")}>
              <p role="status">{e().to_be_tried ? t("equations.trying", { model: e().model }) : t("enhance.working", { done: e().done, all: e().equations })}</p>
              <Button variant="quiet" onClick={() => allow(false)}>
                {t("enhance.stop")}
              </Button>
            </section>
          </Match>
          <Match when={e().state === "rests" && (e().done > 0 || e().at_limit > 0 || e().stopped)}>
            <p class="muted small enhance-done" role="status">
              <Show when={e().done > 0}>{t("enhance.done", { done: equations(e().done), proven: e().proven })} </Show>
              <Show when={e().at_limit > 0}>{t("enhance.at_limit", { papers: papers(e().at_limit) })} </Show>
              <Show when={e().stopped}>{(why) => t("enhance.stopped", { reason: why() })}</Show>
            </p>
          </Match>
        </Switch>
      )}
    </Show>
  );
}

/** In Settings, under the model for equations: may it work by itself? */
export function EnhancingSwitch(): JSX.Element {
  const model = () => languageModels()?.equations;
  const fits = (): boolean => !!model() && (!model()?.fit || model()?.keeps_meaning === true);
  return (
    <Show when={fits()}>
      <label class="enhance-switch">
        <input type="checkbox" role="switch" checked={model()?.enhance === true} onChange={(e) => allow(e.currentTarget.checked)} />
        <span class="task-text">
          <span>{t("enhance.switch")}</span>
          <span class="muted">{t("enhance.switch_note")}</span>
        </span>
      </label>
    </Show>
  );
}
