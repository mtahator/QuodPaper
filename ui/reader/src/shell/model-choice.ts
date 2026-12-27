// The list of models a person picks from, the same wherever a kind of work can be moved (design
// language §17.19): the chat's Model button and the menu of *Understanding papers*.

import type { IconName, RunState } from "@quodpaper/kit";
import { showToast, t } from "@quodpaper/kit";

import { checking, chooseModels, languageModels } from "../assistant/explain";
import { network } from "../references/state";
import { modelName } from "./home-server";
import { type Kind, kindWith, lightOf, servedNow } from "./where-models";

export interface ModelChoice {
  name: string;
  /** Where it runs: `laptop` here, `house` on another computer at home, `cloud` on a service. */
  icon: IconName;
  /** It does this work now. */
  chosen: boolean;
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

/** Every model that can do this kind of work: this computer's in the order chosen, then the servers'.
 *  Picking one moves this kind alone; other work stays where it goes. */
export function modelChoices(kind: Kind): ModelChoice[] {
  const m = languageModels();
  if (!m) return [];
  const served = servedNow(kind, m);
  const servers = m.servers ?? [];
  const moved = (to: string) => kindWith(kind, to, m.runs ?? "local", (m.routes ?? {}) as Record<string, string>, servers);
  const chat = m.models.filter((x) => x.kind === "chat");
  const first = m.order.flatMap((id) => chat.filter((x) => x.id === id));
  const local = [...first, ...chat.filter((x) => !first.includes(x))].map(
    (x, i): ModelChoice => ({
      name: x.name,
      icon: "laptop",
      chosen: !served && i === 0,
      disabled: false,
      tip: t("runs.here"),
      pick: () => void choose({ order: [x.id, ...m.order.filter((id) => id !== x.id)], ...(served ? moved("local") : {}) }),
    }),
  );
  const remote = servers.flatMap((s) =>
    (s.models ?? []).map((model): ModelChoice => {
      const light = lightOf(s, model, checking());
      const cut = network().air_gapped && !s.on_this_computer;
      return {
        name: modelName(model),
        icon: s.on_this_computer ? "laptop" : s.at_home ? "house" : "cloud",
        chosen: served?.server.id === s.id && served.model === model,
        disabled: cut || light === "failed",
        tip: cut ? t("chat.model_cut_off") : light === "failed" ? t("chat.run.unreached") : t("chat.model_on_server", { server: s.name }),
        light,
        pick: () => void choose(moved(`${s.id}/${model}`)),
      };
    }),
  );
  return [...local, ...remote];
}
