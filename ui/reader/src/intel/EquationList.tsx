// Contents → Equations (docs/design/plan-0.3.1.md, phase 3): how many are proven, one button for the
// rest, and each equation as its picture with a small mark.

import type { BlobRef, DocObject, KnownEquation, Paper } from "@quodpaper/bindings";
import { Button, Icon, type IconName, IconButton, type MessageKey, t } from "@quodpaper/kit";
import { For, type JSX, Match, Show, Switch, createEffect, on } from "solid-js";

import { equationsNow, tryEquationModel } from "../assistant/explain";
import { openSettings } from "../shell/settings-page";
import { tokens } from "../shell/where-models";
import { answerEnhance, endOf, enhance, equationsOpen, knownOf, learnEquations, looker, looksWell, runOf, setEquationsOpen, stopEnhance } from "./enhance";
import { canEnhance, type Mark, markOf, tally, TOKENS_EACH } from "./enhance-plan";
import { ObjectPicture } from "./ObjectPicture";
import { modelReady, setPeek } from "./state";

const ICON: Record<Mark, IconName> = { sure: "check", compare: "eye", pick: "circle-alert", unread: "minus" };

export function EquationList(props: { paper: Paper; list: DocObject[]; onGoTo: (page: number, y: number) => void }): JSX.Element {
  createEffect(
    on(
      () => [props.paper.file, props.list] as const,
      ([file]) => void learnEquations(file).catch(() => undefined),
    ),
  );
  const file = (): BlobRef => props.paper.file;
  const of = (o: DocObject): KnownEquation | undefined => knownOf(file())?.find((k) => k.object === o.id);
  const compare = (o: DocObject, e: MouseEvent): void => {
    setPeek({ kind: "object", at: (e.currentTarget as HTMLElement).getBoundingClientRect(), file: file(), object: o });
  };
  return (
    <Show when={props.list.length > 0}>
      <div class="jump jump-equations">
        <button type="button" class="jump-head" aria-expanded={equationsOpen()} onClick={() => setEquationsOpen(!equationsOpen())}>
          <Icon name={equationsOpen() ? "chevron-down" : "chevron-right"} size={14} />
          <span>{t("intel.equations")}</span>
          <span class="muted small">{props.list.length}</span>
        </button>
        <Show when={equationsOpen()}>
          <EnhanceBar paper={props.paper} />
          <ul class="outline">
            <For each={props.list}>
              {(o) => (
                <li class="equation-item" data-mark={markOf(of(o))}>
                  <button type="button" class="outline-title jump-item equation" onClick={() => props.onGoTo(o.rect.page, Math.max(0, o.rect.y0 - 40))}>
                    <ObjectPicture file={file()} rect={o.rect} label={o.label} equation />
                    <span class="jump-label">
                      <strong>{o.label}</strong>
                    </span>
                  </button>
                  <div class="equation-side">
                    <span class="chip" classList={{ ok: markOf(of(o)) === "sure" }}>
                      <Icon name={ICON[markOf(of(o))]} size={12} /> {t(`enhance.mark.${markOf(of(o))}` as MessageKey)}
                    </span>
                    <Switch>
                      <Match when={markOf(of(o)) === "pick"}>
                        <Button variant="quiet" onClick={(e) => compare(o, e)}>
                          {t("enhance.pick_open")}
                        </Button>
                      </Match>
                      <Match when={looksWell() && canEnhance(of(o))}>
                        <IconButton icon="sparkles" size="sm" label={`${t("enhance.one")}: ${o.label ?? ""}`} disabled={!!runOf(file())} onClick={() => void enhance(props.paper.id, file(), [{ object: o.id, page: o.rect.page }])} />
                      </Match>
                    </Switch>
                  </div>
                </li>
              )}
            </For>
          </ul>
        </Show>
      </div>
    </Show>
  );
}

/** The one button, what it does now, or why it is not there. */
function EnhanceBar(props: { paper: Paper }): JSX.Element {
  const file = (): BlobRef => props.paper.file;
  const sum = () => tally(knownOf(file()) ?? []);
  const left = (): KnownEquation[] => [...sum().unread, ...sum().open];
  return (
    <Show when={knownOf(file())}>
      <div class="enhance-bar">
        <span class="enhance-count">{t("enhance.proven", { n: sum().proven, all: sum().all })}</span>
        <Show when={sum().toPick > 0}>
          <span class="muted small">{t("enhance.to_pick", { n: sum().toPick })}</span>
        </Show>
        <Switch>
          <Match when={runOf(file())} keyed>
            {(r) => (
              <Show
                when={r.step === "asking" && r.from === "list"}
                fallback={
                  <div class="enhance-run">
                    <span role="status">{t(r.step === "reading" ? "enhance.reading" : "enhance.looking", { done: r.done, all: r.of })}</span>
                    <Button variant="quiet" onClick={() => stopEnhance(file())}>
                      {t("enhance.stop")}
                    </Button>
                  </div>
                }
              >
                <div class="enhance-ask">
                  <p>{looker()?.server.on_this_computer ? t("enhance.consent_here", { n: r.of, model: looker()?.model ?? "" }) : t("enhance.consent", { n: r.of, server: looker()?.server.name ?? "", tokens: tokens(r.of * TOKENS_EACH) })}</p>
                  <div class="row">
                    <Button variant="primary" onClick={() => answerEnhance(file(), true)}>
                      {t("enhance.yes")}
                    </Button>
                    <Button onClick={() => answerEnhance(file(), false)}>{t("intel.not_now")}</Button>
                  </div>
                </div>
              </Show>
            )}
          </Match>
          <Match when={left().length === 0}>{null}</Match>
          <Match when={!modelReady("latex-ocr")}>
            <Why text={t("enhance.needs_ocr")} button={t("intel.latex_offer")} run={() => openSettings("models")} />
          </Match>
          <Match when={looksWell()}>
            <Button variant="primary" icon="sparkles" onClick={() => void enhance(props.paper.id, file(), left())}>
              {t("enhance.all", { n: left().length })}
            </Button>
          </Match>
          <Match when={equationsNow().is === "none"}>
            <Why text={t("enhance.no_model")} button={t("nomodel.connect")} run={() => openSettings("llm")} />
          </Match>
          <Match when={equationsNow().is === "trying"}>
            <p class="muted small" role="status">
              {t("equations.trying", { model: looker()?.model ?? "" })}
            </p>
          </Match>
          <Match when={equationsNow().is === "mistakes" || equationsNow().is === "slow"}>
            <Why text={t(`enhance.unfit.${equationsNow().is}` as MessageKey)} button={t("enhance.choose_another")} run={() => openSettings("llm")} />
          </Match>
          <Match when={true}>
            <Why text={t("enhance.unchecked", { model: looker()?.model ?? "" })} button={t("equations.check")} run={() => void tryEquationModel()} />
          </Match>
        </Switch>
        <Show when={!runOf(file()) && endOf(file())}>{(why) => <p class="error small">{why()}</p>}</Show>
      </div>
    </Show>
  );
}

function Why(p: { text: string; button: string; run: () => void }): JSX.Element {
  return (
    <div class="enhance-why">
      <span class="muted small">{p.text}</span>
      <Button variant="quiet" onClick={p.run}>
        {p.button}
      </Button>
    </div>
  );
}

/** In the AI outline: one line that leads to the button above. */
export function EnhanceLine(props: { paper: Paper; onShow: () => void }): JSX.Element {
  createEffect(
    on(
      () => props.paper.file,
      (file) => void learnEquations(file).catch(() => undefined),
    ),
  );
  const left = (): number => {
    const s = tally(knownOf(props.paper.file) ?? []);
    return s.unread.length + s.open.length;
  };
  return (
    <Show when={left() > 0}>
      <p class="muted small enhance-line">
        {t("enhance.line", { n: left() })}{" "}
        <button type="button" class="link-button" onClick={() => (setEquationsOpen(true), props.onShow())}>
          {t("enhance.show")}
        </button>
      </p>
    </Show>
  );
}
