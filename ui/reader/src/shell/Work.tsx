// What a service does, kind by kind, the model that checks equations, and the limit for a paper
// (docs/design/plan-0.3.1.md, phase 1b). One part, used where a service is connected and in
// Settings, so both say the same in the same words.

import { Button, Icon, type MessageKey, RunDot, type RunState, Segmented, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal } from "solid-js";

import { equationsNow, tryEquationModel } from "../assistant/explain";
import { EQUATIONS, type EquationState, LIMITS, type Limit, limitOf, ROUTED, tokens, USES, type Work } from "./where-models";

/** One row for each kind of work: a switch, what it does, how much it uses, and its model. */
export function WorkRows(p: {
  /** The model that does it, as `<server id>/<model>`; null when it is switched off. */
  to: (kind: Work) => string | null;
  /** The models to pick from; one or none shows no list. */
  models: readonly (readonly [string, string])[];
  /** What happens to work that is switched off. */
  off: (kind: Work) => string;
  onSwitch: (kind: Work, on: boolean) => void;
  onModel?: (kind: Work, to: string) => void;
  disabled?: boolean;
  /** Said under a row that is on. */
  under?: (kind: Work) => JSX.Element;
}): JSX.Element {
  return (
    <ul class="task-rows">
      <For each={ROUTED}>
        {(kind) => {
          const name = t(`runs.kind.${kind}`);
          return (
            <li class="task-row" data-kind={kind} data-on={p.to(kind) !== null}>
              <label class="task-what">
                <input type="checkbox" role="switch" checked={p.to(kind) !== null} disabled={p.disabled} onChange={(e) => p.onSwitch(kind, e.currentTarget.checked)} />
                <span class="task-text">
                  <strong>{name}</strong>
                  <span class="muted">{t(`runs.line.${kind}`)}</span>
                </span>
              </label>
              <div class="task-side">
                <Show when={p.to(kind)} fallback={<span class="muted small task-off">{p.off(kind)}</span>}>
                  {(to) => (
                    <>
                      <span class="task-uses" data-uses={USES[kind]}>
                        {t(`runs.uses.${USES[kind]}`)}
                      </span>
                      <Show when={p.models.length > 1}>
                        <select class="ep-input" aria-label={t("runs.model_for", { work: name })} value={to()} disabled={p.disabled} onChange={(e) => p.onModel?.(kind, e.currentTarget.value)}>
                          <For each={p.models}>{([v, label]) => <option value={v}>{label}</option>}</For>
                        </select>
                      </Show>
                    </>
                  )}
                </Show>
              </div>
              <Show when={p.to(kind) !== null && p.under}>{(under) => under()(kind)}</Show>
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

/** Under the row of equations: how good its model is. */
export const underWork = (kind: Work): JSX.Element => (kind === EQUATIONS ? <EquationModel /> : null);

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
