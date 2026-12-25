// The one way the app says that no language model is there, with the way to Settings.

import { Button, t } from "@quodpaper/kit";
import type { JSX } from "solid-js";

import { setSettingsOpen } from "../intel/state";
import { type Failure, needsModel, saidNothing } from "./engine-call";

/** `leave` closes what is shown, so that Settings is not behind it. */
export function NoModel(props: { leave?: () => void }): JSX.Element {
  return (
    <>
      <p>{t("explain.no_model")}</p>
      <Button icon="settings" onClick={() => (props.leave?.(), setSettingsOpen(true))}>
        {t("explain.open_settings")}
      </Button>
    </>
  );
}

/** One wording for a failure said in words: nothing for a cancelled call. */
export function why(f: Pick<Failure, "kind" | "message">): string {
  if (needsModel(f.kind)) return t("explain.no_model");
  if (saidNothing(f.kind)) return t("explain.empty_answer");
  return f.kind === "cancelled" ? "" : f.message;
}
