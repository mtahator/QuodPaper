// What a service does, kind by kind, the model that checks equations, and the limit for a paper
// (docs/design/plan-0.3.1.md, phase 1b). One part, used where a service is connected and in
// Settings, so both say the same in the same words.

import { Button, Icon, type MessageKey, RunDot, type RunState, Segmented, t } from "@quodpaper/kit";
import type { LlmModels } from "@quodpaper/bindings";
import { For, type JSX, Show, createMemo, createSignal } from "solid-js";

import { checking, equationsNow, tryEquationModel } from "../assistant/explain";
import { EnhancingSwitch } from "../connections/Enhancing";
import { modelName } from "./home-server";
import type { Editing } from "./Models";
import { Fault } from "./ModelState";
import { EQUATIONS, type EquationState, isNear, LIMITS, type Limit, limitOf, modelsOf, plain, ROUTED, servedNow, standingOf, tokens, USES, whereTo, withWork, WORK_ICON, type Work } from "./where-models";

/** Where a model is connected, one row for each kind of work: a switch, what it does, and how much it uses. */
export function WorkRows(p: {
  /** Whether the new model does it. */
  on: (kind: Work) => boolean;
  /** What happens to work that is switched off. */
  off: (kind: Work) => string;
  onSwitch: (kind: Work, on: boolean) => void;
}): JSX.Element {
  return (
    <ul class="task-rows">
      <For each={ROUTED}>
        {(kind) => {
          const name = t(`runs.kind.${kind}`);
          return (
            <li class="task-row" data-kind={kind} data-on={p.on(kind)}>
              <label class="task-what">
                <input type="checkbox" role="switch" checked={p.on(kind)} onChange={(e) => p.onSwitch(kind, e.currentTarget.checked)} />
                <span class="task-text">
                  <strong>{name}</strong>
                  <span class="muted">{t(`runs.line.${kind}`)}</span>
                </span>
              </label>
              <div class="task-side">
                <Show when={p.on(kind)} fallback={<span class="muted small task-off">{p.off(kind)}</span>}>
                  <span class="task-uses" data-uses={USES[kind]}>
                    {t(`runs.uses.${USES[kind]}`)}
                  </span>
                </Show>
              </div>
            </li>
          );
        }}
      </For>
    </ul>
  );
}

const DOT: Record<EquationState["is"], RunState> = { none: "off", off: "off", offered: "off", trying: "loading", unknown: "off", fault: "off", suitable: "ok", mistakes: "failed", slow: "failed" };

function said(s: EquationState): string {
  switch (s.is) {
    case "none":
    case "off":
    case "offered":
      return "";
    case "trying":
      return t("equations.trying", { model: s.model });
    case "unknown":
      return t("equations.unknown");
    case "fault":
      return t("equations.fault", { reason: s.why });
    default:
      return t(`equations.${s.is}` as MessageKey, { right: s.check.right, of: s.check.of, s: Math.max(1, Math.round(s.check.ms / 1000)) });
  }
}

/** The second verdict of the same check: may the connections use what it reads by itself? */
const forLinks = (s: EquationState): MessageKey | null => ("check" in s ? (s.check.keeps_meaning ? "equations.for_links" : "equations.not_for_links") : null);

/** Whether the model chosen for equations is good enough, in one line, with *Check again*. */
export function EquationModel(): JSX.Element {
  return (
    <Show when={!["none", "off", "offered"].includes(equationsNow().is)}>
      <div class="equation-model" data-fit={equationsNow().is}>
        <RunDot state={DOT[equationsNow().is]} />
        <span role="status">
          {said(equationsNow())}
          <Show when={forLinks(equationsNow())}>{(says) => <span class="muted equation-links">{t(says())}</span>}</Show>
        </span>
        <Show when={equationsNow().is !== "trying"}>
          <Button variant="quiet" onClick={() => void tryEquationModel()}>
            {t(equationsNow().is === "unknown" ? "equations.check" : "equations.check_again")}
          </Button>
        </Show>
      </div>
    </Show>
  );
}

/** One model for each kind of work beside the chat, from the models of the mode, or none. */
export function WorkTiles(p: { all: LlmModels | null; disabled: boolean; onChoose: (routes: Record<string, string>) => void; onMend: (e: Editing) => void }): JSX.Element {
  return (
    <div class="ai-part">
      <h3>{t("ai.work")}</h3>
      <ul class="work-tiles">
        <For each={ROUTED.filter((k) => k !== "chat")}>
          {(kind) => {
            const models = createMemo(() => modelsOf(p.all).filter((m) => kind !== EQUATIONS || m.server));
            const to = (): string => plain(whereTo(kind, p.all), p.all) ?? "";
            const model = () => models().find((m) => m.to === to());
            /** What is chosen and not among them: nothing, or a model that is gone. */
            const other = (): boolean => to() !== "off" && !models().some((m) => m.to === to());
            const online = (): boolean => {
              const s = servedNow(kind, p.all)?.server;
              return !!s && !isNear(s);
            };
            const id = `work-${kind}`;
            return (
              <li class="work-tile" data-kind={kind}>
                <span class="work-head">
                  <Icon name={WORK_ICON[kind]} size={18} />
                  <label for={id}>
                    <strong>{t(`runs.kind.${kind}`)}</strong>
                  </label>
                  <Show when={model()}>{(m) => <Fault m={m()} s={standingOf(m(), checking())} onOpen={() => p.onMend({ to: m().to, mend: true })} />}</Show>
                </span>
                <span class="muted small" id={`${id}-line`}>
                  {t(`runs.line.${kind}`)} <Show when={online()}>{t(`runs.uses.${USES[kind]}`)}.</Show>
                </span>
                {/* Written again when the list changes: a select keeps no value that is not in it. */}
                <Show when={models()} keyed>
                  {(list) => (
                    <select id={id} class="ep-select" aria-describedby={`${id}-line`} value={to()} disabled={p.disabled || (kind === EQUATIONS && list.length === 0)} onChange={(e) => p.onChoose(withWork(p.all, kind, e.currentTarget.value))}>
                      <Show when={other()}>
                        <option value={to()} disabled>
                          {to() === "" ? t("runs.not_chosen") : t("ai.work.gone")}
                        </option>
                      </Show>
                      <For each={list}>{(m) => <option value={m.to}>{m.server ? `${modelName(m.name)} · ${m.server.name}` : m.name}</option>}</For>
                      <option value="off">{t("ai.work.off")}</option>
                    </select>
                  )}
                </Show>
                <Show when={kind === EQUATIONS}>
                  <Show when={models().length > 0} fallback={<span class="muted small">{t("ai.work.equations_here")}</span>}>
                    <SendsPictures />
                  </Show>
                  <EquationModel />
                  <EnhancingSwitch />
                </Show>
              </li>
            );
          }}
        </For>
      </ul>
    </div>
  );
}

/** The most a service may use for one paper; a number of one's own only where each kind is chosen. */
export function PaperLimit(p: { limit: number; own: boolean; onChange: (limit: number) => void }): JSX.Element {
  const [typing, setTyping] = createSignal(false);
  const now = (): Limit => (typing() ? "own" : limitOf(p.limit));
  const options = (): { value: Limit; label: string }[] =>
    ([...(Object.keys(LIMITS) as Limit[]), ...(p.own || now() === "own" ? ["own" as const] : [])] as Limit[]).map((value) => ({ value, label: t(`limit.${value}`) }));
  const pick = (l: Limit): void => {
    setTyping(l === "own");
    if (l !== "own") p.onChange(LIMITS[l]);
  };
  const keep = (text: string): void => {
    const n = Math.round(Number(text));
    if (n >= 1000) p.onChange(n);
  };
  return (
    <div class="paper-limit">
      <div class="task-text">
        <strong>{t("limit.title")}</strong>
        <span class="muted">{t("limit.note")}</span>
      </div>
      <Segmented label={t("limit.title")} value={now()} options={options()} onChange={pick} />
      <Show when={now() === "own"} fallback={<span class="muted small">{p.limit === 0 ? t("limit.is_none") : t("limit.is", { n: tokens(p.limit) })}</span>}>
        <label class="settings-row">
          <span>{t("limit.tokens")}</span>
          <input class="ep-input" type="number" min="1000" step="1000" value={p.limit || LIMITS.normal} onChange={(e) => keep(e.currentTarget.value)} />
        </label>
      </Show>
    </div>
  );
}

/** Before a service is chosen for everything: what this sends. */
export function SendsPictures(): JSX.Element {
  return (
    <p class="muted sends-pictures">
      <Icon name="cloud" size={14} />
      <span>
        {t("runs.pictures")} {t("equations.before")}
      </span>
    </p>
  );
}
