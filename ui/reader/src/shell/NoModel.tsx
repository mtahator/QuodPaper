// The one way the app says that no language model is there, on this computer or on a service, with
// the way to connect one (design language §11): a card, a row of a menu, or a short message.

import { Button, Icon, type MenuItem, showToast, t } from "@quodpaper/kit";
import type { JSX } from "solid-js";

import { type Failure, needsModel, saidNothing } from "./engine-call";
import { openSettings } from "./settings-page";

/** `leave` closes what is shown, so that Settings is not behind it. */
export function NoModel(props: { leave?: () => void }): JSX.Element {
  return (
    <div class="no-model" role="note">
      <Icon name="unplug" size={18} />
      <div class="no-model-text">
        <strong>{t("nomodel.title")}</strong>
        <p>{t("explain.no_model")}</p>
      </div>
      <Button variant="primary" onClick={() => (props.leave?.(), openSettings("llm"))}>
        {t("nomodel.connect")}
      </Button>
    </div>
  );
}

/** In a menu, in the place of what needs a model. */
export const connectItem = (): MenuItem => ({ label: t("nomodel.menu"), icon: "unplug", run: () => openSettings("llm") });

/** Where there is no room for the card: a short message with the same button. */
export const sayNoModel = (text = t("explain.no_model")): void => showToast(text, { label: t("nomodel.connect"), run: () => openSettings("llm") });

/** One wording for a failure said in words: nothing for a cancelled call. */
export function why(f: Pick<Failure, "kind" | "message">): string {
  if (needsModel(f.kind)) return t("explain.no_model");
  if (saidNothing(f.kind)) return t("explain.empty_answer");
  return f.kind === "cancelled" ? "" : f.message;
}
