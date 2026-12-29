// *Enhance* on the card of an equation that is not proven (ADR-019). Only when the person
// chose a model for equations; it says where the picture goes, once per paper, before it is sent.
// The work is that of `enhance.ts`: closing the card does not end it.

import type { BlobRef, DocObject, Equation } from "@quodpaper/bindings";
import { Button, Icon, t } from "@quodpaper/kit";
import { type JSX, Match, Show, Switch, createSignal, onCleanup } from "solid-js";

import { equationsNow } from "../assistant/explain";
import { bus } from "../host";
import { answerEnhance, endOf, enhance, looker, onEnhanced, runOf, stopEnhance } from "./enhance";

export function CheckWithModel(props: { file: BlobRef; paper: string; object: DocObject; onDone: (e: Equation) => void }): JSX.Element {
  const [failed, setFailed] = createSignal(false);
  /** The model did not pass its check: it may be used by hand, with a word about it. */
  const unfit = (): "mistakes" | "slow" | null => {
    const is = equationsNow().is;
    return is === "mistakes" || is === "slow" ? is : null;
  };
  /** The run is about this equation; another one is waited for. */
  const mine = () => {
    const r = runOf(props.file);
    return r?.from === "card" && r.only === props.object.id ? r : null;
  };

  const check = async (): Promise<void> => {
    setFailed(false);
    const { id, rect } = props.object;
    setFailed((await enhance(props.paper, props.file, [{ object: id, page: rect.page }], "card")) === "failed");
  };
  // Also when the run was started elsewhere: from the message after copying, or Contents.
  const reload = (): void => void bus("document.equation", { file: props.file, object: { page: props.object.rect.page, id: props.object.id } }).then(props.onDone, () => undefined);
  onCleanup(onEnhanced(props.file, props.object.id, reload));

  return (
    <Show when={looker()}>
      {(by) => (
        <div class="equation-check">
          <Switch
            fallback={
              <Button variant="quiet" icon="sparkles" disabled={!!runOf(props.file)} onClick={() => void check()}>
                {t("intel.latex_ask", { model: by().model })}
              </Button>
            }
          >
            <Match when={mine()?.step === "asking"}>
              <p class="small">{by().server.on_this_computer ? t("intel.latex_consent_here", { model: by().model }) : t("intel.latex_consent", { server: by().server.name })}</p>
              <Show when={by().offered}>
                <p class="small">{t("enhance.consent_first", { model: by().model })}</p>
              </Show>
              <Button variant="quiet" onClick={() => answerEnhance(props.file, false)}>
                {t("intel.not_now")}
              </Button>
              <Button variant="primary" onClick={() => answerEnhance(props.file, true)}>
                {t(by().server.on_this_computer ? "intel.latex_check" : "intel.latex_send")}
              </Button>
            </Match>
            <Match when={mine()}>
              <p class="muted small" role="status">
                {t(mine()?.step === "trying" ? "equations.trying" : "intel.latex_asking", { model: by().model })}
              </p>
              <Button variant="quiet" onClick={() => stopEnhance(props.file)}>
                {t("common.cancel")}
              </Button>
            </Match>
          </Switch>
          <Show when={!mine() && unfit()}>
            {(why) => (
              <p class="muted small equation-unfit">
                <Icon name="circle-alert" size={14} />
                <span>{t(`intel.latex_not_fit.${why()}`, { model: by().model })}</span>
              </p>
            )}
          </Show>
          <Show when={failed() && endOf(props.file)}>
            <p class="error small">{endOf(props.file)}</p>
          </Show>
        </div>
      )}
    </Show>
  );
}
