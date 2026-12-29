// Contents → Equations (docs/design/plan-0.3.1.md, phase 3): how many are proven, one button for the
// rest, and each equation as its picture with a small mark.

import type { BlobRef, DocObject, KnownEquation, Paper } from "@quodpaper/bindings";
import { Button, Icon, type IconName, IconButton, type MessageKey, openMenu, t } from "@quodpaper/kit";
import { For, type JSX, Match, Show, Switch, createEffect, on } from "solid-js";

import { equationsNow, languageModels, tryEquationModel } from "../assistant/explain";
import { openSettings } from "../shell/settings-page";
import { tokens } from "../shell/where-models";
import { answerEnhance, endOf, enhance, equationsOpen, knownOf, learnEquations, looker, looksWeak, looksWell, runOf, setEquationsOpen, stopEnhance } from "./enhance";
import { canEnhance, type Mark, markOf, tally } from "./enhance-plan";
import { copyLatex } from "./copy-latex";
import { equationMenu } from "./equation-menu";
import { ObjectPicture } from "./ObjectPicture";
import { modelReady } from "./state";

/** All but *Sure* open the card. The ticks differ in colour and in what they say; *Likely right* has no ring. */
const ICON: Record<Mark, IconName> = { confirmed: "circle-check", sure: "circle-check", likely: "check", compare: "circle-alert", pick: "columns-2", edited: "pencil", unread: "circle" };

export function EquationList(props: { paper: Paper; list: DocObject[]; onGoTo: (page: number, y: number) => void; onShow: (o: DocObject, edit: boolean) => void }): JSX.Element {
  createEffect(
    on(
      () => [props.paper.file, props.list] as const,
      ([file]) => void learnEquations(file).catch(() => undefined),
    ),
  );
  const file = (): BlobRef => props.paper.file;
  const of = (o: DocObject): KnownEquation | undefined => knownOf(file())?.find((k) => k.object === o.id);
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
              {(o) => <EquationItem paper={props.paper} object={o} known={of(o)} onGoTo={props.onGoTo} onShow={props.onShow} />}
            </For>
          </ul>
        </Show>
      </div>
    </Show>
  );
}

const nameIn = (o: DocObject): string => t("enhance.equation", { label: o.label ?? "" }).trim();

/** One equation: its picture, its number with the mark beside it, and its menu. */
function EquationItem(props: { paper: Paper; object: DocObject; known: KnownEquation | undefined; onGoTo: (page: number, y: number) => void; onShow: (o: DocObject, edit: boolean) => void }): JSX.Element {
  let item!: HTMLLIElement;
  const file = (): BlobRef => props.paper.file;
  const mark = (): Mark => markOf(props.known);
  const go = (): void => props.onGoTo(props.object.rect.page, Math.max(0, props.object.rect.y0 - 40));
  /** A model that is not known to be good enough works by hand only: the card says so, and has the button. */
  const enhanceIt = (): void => (looksWell() ? void enhance(props.paper.id, file(), [{ object: props.object.id, page: props.object.rect.page }]) : props.onShow(props.object, false));
  const menu = (e: MouseEvent): void => {
    e.preventDefault();
    const at = item.getBoundingClientRect();
    // The menu key has no place of its own.
    const under = e.clientX > 0 && e.clientY > 0 ? { x: e.clientX, y: e.clientY } : { x: at.left + 24, y: at.top + 24 };
    openMenu(
      nameIn(props.object),
      equationMenu(props.known, {
        show: (edit) => props.onShow(props.object, edit),
        copy: () => copyLatex({ paper: props.paper.id, file: file(), object: props.object, at }),
        enhance: enhanceIt,
      }),
      under,
    );
  };
  return (
    <li ref={item} class="equation-item" data-mark={mark()} onContextMenu={menu}>
      <button type="button" class="outline-title jump-item equation" aria-label={nameIn(props.object)} onClick={go}>
        <ObjectPicture file={file()} rect={props.object.rect} label={props.object.label} equation />
      </button>
      <div class="equation-side">
        {/* The same as the picture, for the mouse. */}
        <strong class="equation-number" onClick={go}>
          {props.object.label}
        </strong>
        <Show
          when={mark() !== "sure"}
          fallback={
            <span class="equation-mark-icon" role="img" data-mark="sure" aria-label={t("enhance.mark.sure")} data-tip={t("intel.latex_sure_tip")}>
              <Icon name={ICON.sure} size={16} />
            </span>
          }
        >
          <IconButton class="equation-open" size="sm" data-mark={mark()} icon={ICON[mark()]} label={t(`enhance.open.${mark()}` as MessageKey, { name: nameIn(props.object) })} onClick={() => props.onShow(props.object, false)} />
        </Show>
        <Show when={looker() && equationsNow().is !== "trying" && canEnhance(props.known)}>
          <IconButton icon="sparkles" size="sm" class="equation-enhance" label={`${t("enhance.one")}: ${props.object.label ?? ""}`} disabled={!!runOf(file())} onClick={enhanceIt} />
        </Show>
      </div>
    </li>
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
        <Show when={sum().likely > 0}>
          <span class="muted small" data-tip={t("intel.latex_likely_tip")}>
            {t("enhance.likely", { n: sum().likely })}
          </span>
        </Show>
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
                    <span role="status">{r.step === "trying" ? t("equations.trying", { model: looker()?.model ?? "" }) : t(r.step === "reading" ? "enhance.reading" : "enhance.looking", { done: r.done, all: r.of })}</span>
                    <Button variant="quiet" onClick={() => stopEnhance(file())}>
                      {t("enhance.stop")}
                    </Button>
                  </div>
                }
              >
                <div class="enhance-ask">
                  <p>{looker()?.server.on_this_computer ? t("enhance.consent_here", { n: r.of, model: looker()?.model ?? "" }) : t("enhance.consent", { n: r.of, server: looker()?.server.name ?? "", tokens: tokens(r.tokens ?? 0) })}</p>
                  <Show when={looker()?.offered}>
                    <p>{t("enhance.consent_first", { model: looker()?.model ?? "" })}</p>
                  </Show>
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
          <Match when={!languageModels()}>{null}</Match>
          <Match when={looksWell() || looksWeak()}>
            <Button variant={looksWell() ? "primary" : undefined} icon="sparkles" onClick={() => void enhance(props.paper.id, file(), left())}>
              {t("enhance.all", { n: left().length })}
            </Button>
            <Show when={looksWeak()}>
              <Why text={t(`enhance.unfit.${equationsNow().is}` as MessageKey, { model: looker()?.model ?? "" })} button={t("enhance.choose_another")} run={() => openSettings("llm")} />
            </Show>
          </Match>
          <Match when={equationsNow().is === "none"}>
            <Why text={t("enhance.no_model")} button={t("nomodel.connect")} run={() => openSettings("llm")} />
          </Match>
          <Match when={equationsNow().is === "off"}>
            <p class="muted small">
              {t("enhance.off")}{" "}
              <button type="button" class="link-button" onClick={() => openSettings("llm")}>
                {t("enhance.off_open")}
              </button>
            </p>
          </Match>
          <Match when={equationsNow().is === "trying"}>
            <p class="muted small" role="status">
              {t("equations.trying", { model: looker()?.model ?? "" })}
            </p>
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
