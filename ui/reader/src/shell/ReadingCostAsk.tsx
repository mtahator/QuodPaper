// Before a service reads many papers by itself: about how many tokens that takes, and whether to
// start (engines/knowledge/CONTRACT.md, *Before many papers are read*).

import { Button, Dialog, t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

import { answerCost, digestStatus } from "../assistant/ask";
import { setUnderstandOn, understandOn } from "../assistant/understand";
import { tokens } from "./where-models";

export function ReadingCostAsk(): JSX.Element {
  const cost = () => {
    const c = digestStatus()?.cost;
    return understandOn() && c && !c.later ? c : null;
  };
  return (
    <Show when={cost()}>
      {(c) => (
        <Dialog
          title={t("cost.title", { n: c().papers })}
          onCancel={() => void answerCost(false)}
          actions={
            <>
              <Button variant="quiet" onClick={() => setUnderstandOn(false)}>
                {t("cost.stop")}
              </Button>
              <Button onClick={() => void answerCost(false)}>{t("cost.later")}</Button>
              <Button variant="primary" data-autofocus onClick={() => void answerCost(true)}>
                {t("cost.start")}
              </Button>
            </>
          }
        >
          <p>
            <strong>{t("cost.total", { tokens: tokens(c().tokens) })}</strong>
          </p>
          <p>{c().links ? t("cost.what_links") : t("cost.what")}</p>
          <p class="muted">{t("cost.without")}</p>
        </Dialog>
      )}
    </Show>
  );
}
