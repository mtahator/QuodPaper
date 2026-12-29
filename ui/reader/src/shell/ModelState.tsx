// How a model is shown wherever one is named (docs/design/plan-0.3.1.md): the tile of where it runs,
// its dot, and the "!" that says what is wrong and what to do. The cards, the kinds of work, the
// chat's menu and the edit panel all use these.

import { Icon, type IconName, RunDot, type RunState, t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

import { languageModels, runtimeStatus } from "../assistant/explain";
import { whyNot } from "./connect";
import { modelName } from "./home-server";
import { faulty, type Offered, placeOf, type Standing } from "./where-models";

const PLACE_ICON = { online: "cloud", here: "laptop", home: "server" } as const satisfies Record<string, IconName>;
export const iconOf = (m: Offered): IconName => PLACE_ICON[placeOf(m)];

/** The sign of the server that answers, by its name. */
export function serverIcon(name: string): IconName {
  const s = languageModels()?.servers?.find((x) => x.name === name);
  return s?.on_this_computer ? PLACE_ICON.here : s?.at_home ? PLACE_ICON.home : PLACE_ICON.online;
}

/** The size of a file, as it is said everywhere here. */
export const fileSize = (n: number): string => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1e6))} MB`);

/** One of our own signs on a soft ground of its colour. */
export function Tile(p: { icon: IconName; tint?: string }): JSX.Element {
  return (
    <span class="ai-tile" data-tint={p.tint} aria-hidden="true">
      <Icon name={p.icon} size={18} />
    </span>
  );
}

/** Where a model runs, in words: the service, this computer with its program, or the home server. */
export function whereOf(m: Offered): string {
  const place = placeOf(m);
  if (place === "online") return m.server?.name ?? "";
  return [t(place === "here" ? "ai.where.here" : "ai.where.home"), m.server?.name].filter(Boolean).join(" · ");
}

export const shortName = (m: Offered): string => (m.server ? modelName(m.name) : m.name);

/** What a service's own words mean and what to do about it. */
export function sayWhy(error: string): string {
  const why = whyNot(error);
  if (why === "key" || why === "credit" || why === "busy") return t(`ai.why.${why}`);
  return t(`connect.why.${why}`) + (why === "other" ? ` ${error}` : "");
}

/** What a state means and what to do about it. */
export function sayState(m: Offered, s: Standing): string {
  if (m.local?.problem) return t("llm.problem", { why: m.local.problem });
  switch (s.state) {
    case "key":
    case "credit":
      return t(`ai.why.${s.state}`);
    case "busy":
      return s.again ? `${t("ai.why.busy")} ${t("ai.why.again", { time: new Date(s.again).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) })}` : t("ai.why.busy");
    case "silent":
      return t(`connect.why.${s.why ?? "other"}`) + (s.why === "other" && s.error ? ` ${s.error}` : "");
    default:
      return t(`ai.state.${s.state}`);
  }
}

/** The dot of a model on the list; its words are for the pointer and the screen reader. */
export function StateDot(p: { m: Offered; s: Standing }): JSX.Element {
  // The words of a fault are those of its "!".
  const words = (): string => (faulty(p.s) ? t("ai.state.fault") : sayState(p.m, p.s));
  return (
    <span class="ai-dot" role="status" data-state={p.s.state} data-tip={words()}>
      <RunDot state={p.s.run} />
      <span class="sr-only">{words()}</span>
    </span>
  );
}

/** Something is wrong: one sign, its explanation on hover, focus and for the screen reader; pressed, it opens where it is put right. */
export function Fault(p: { m: Offered; s: Standing; onOpen?: () => void }): JSX.Element {
  const words = (): string => sayState(p.m, p.s);
  return (
    <Show when={faulty(p.s)}>
      <Show
        when={p.onOpen}
        fallback={
          <span class="ai-fault" data-tip={words()}>
            <span aria-hidden="true">!</span>
            <span class="sr-only">{words()}</span>
          </span>
        }
      >
        <button type="button" class="ai-fault" data-tip={words()} aria-label={`${shortName(p.m)}: ${words()}`} onClick={() => p.onOpen?.()}>
          !
        </button>
      </Show>
    </Show>
  );
}

/** Where the model on this computer is now: on the graphics card, on the processor, or not running. */
export function runHere(): RunState {
  const r = runtimeStatus();
  if (!r || r.state === "stopped") return "off";
  if (r.state === "starting") return "loading";
  if (r.state === "failed") return "failed";
  return r.place === "all" ? "gpu" : r.place === "part" ? "part" : "cpu";
}
