// The list of models a person picks from, the same wherever a kind of work can be moved (design
// language §17.19): the chat's Model button and the menu of *Understanding papers*.

import type { IconName, RunState } from "@quodpaper/kit";
import { showToast, t } from "@quodpaper/kit";

import { checking, chooseModels, languageModels } from "../assistant/explain";
import { network } from "../references/state";
import { iconOf, sayState, shortName, whereOf } from "./ModelState";
import { chatMenu, faulty, type Kind, modelsOf, type Offered, plain, standingOf, type Standing, whereTo, withWork } from "./where-models";

export interface ModelChoice {
  model: Offered;
  name: string;
  /** Where it runs: `laptop` here, `server` on another computer at home, `cloud` on a service. */
  icon: IconName;
  where: string;
  state: Standing;
  /** It does this work now. */
  chosen: boolean;
  /** Air-gapped: it cannot be asked. A fault does not take a model out of reach. */
  disabled: boolean;
  tip: string;
  /** The dot of a server's model; the local ones have one dot together. */
  light?: RunState;
  pick: () => void;
}

async function choose(choice: Parameters<typeof chooseModels>[0]): Promise<void> {
  try {
    await chooseModels(choice);
  } catch (e) {
    showToast(e instanceof Error ? e.message : String(e));
  }
}

function choice(m: Offered, chosen: boolean, pick: () => void): ModelChoice {
  const state = standingOf(m, checking());
  const cut = network().air_gapped && !!m.server && !m.server.on_this_computer;
  const tip = cut ? t("chat.model_cut_off") : faulty(state) ? sayState(m, state) : m.server && !m.server.on_this_computer ? t("chat.model_on_server", { server: m.server.name }) : t("runs.here");
  return { model: m, name: shortName(m), icon: iconOf(m), where: whereOf(m), state, chosen, disabled: cut, tip, ...(m.server ? { light: state.run } : {}), pick };
}

/** Every model of the mode, for one kind of work beside the chat; picking one moves that work alone. */
export function modelChoices(kind: Exclude<Kind, "chat">): ModelChoice[] {
  const all = languageModels();
  const now = plain(whereTo(kind, all), all);
  return modelsOf(all).map((m) => choice(m, m.to === now, () => void choose({ routes: withWork(all, kind, m.to) })));
}

/** The menu of the chat: only the models ticked for it in the mode that is on. */
export const chatChoices = (now: string | null, pick: (to: string) => void): ModelChoice[] =>
  chatMenu(languageModels()).map((m) => choice(m, m.to === now, () => {
    pick(m.to);
    void choose({ chat_model: m.to });
  }));
