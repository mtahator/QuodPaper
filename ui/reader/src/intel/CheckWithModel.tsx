// "Check with a model" on the card of an equation that is not proven (ADR-019). Only when the person
// chose a model for equations; it says where the picture goes, once per paper, before it is sent.

import type { BlobRef, DocObject, Equation } from "@quodpaper/bindings";
import { Button, t } from "@quodpaper/kit";
import { type JSX, Show, createSignal, onCleanup } from "solid-js";

import { languageModels } from "../assistant/explain";
import { bus, cancelCall } from "../host";
import { failureOf } from "../shell/engine-call";
import { EQUATIONS, servedNow } from "../shell/where-models";

/** Papers whose equations may be shown to a server's model: `<paper> <server id>`. */
const agreed = new Set<string>();

export function CheckWithModel(props: { file: BlobRef; paper: string; object: DocObject; onDone: (e: Equation) => void }): JSX.Element {
  const [asking, setAsking] = createSignal(false);
  const [call, setCall] = createSignal<string | null>(null);
  const [error, setError] = createSignal("");
  const by = (): ReturnType<typeof servedNow> => servedNow(EQUATIONS, languageModels() ?? null);
  const key = (): string => `${props.paper} ${by()?.server.id ?? ""}`;
  const stop = (): void => {
    const id = call();
    if (id) void cancelCall(id);
    setCall(null);
  };
  onCleanup(stop);

  const check = async (): Promise<void> => {
    agreed.add(key());
    const id = crypto.randomUUID();
    setAsking(false);
    setError("");
    setCall(id);
    try {
      const e = await bus("document.correct_equation", { file: props.file, object: { page: props.object.rect.page, id: props.object.id }, consent: true }, { id });
      if (call() === id) props.onDone(e);
    } catch (e) {
      const f = failureOf(e);
      if (call() === id && f.kind !== "cancelled") setError(f.kind === "remote_not_allowed" ? t("intel.latex_offline") : t("intel.latex_failed", { reason: f.message }));
    } finally {
      if (call() === id) setCall(null);
    }
  };

  return (
    <Show when={by()} keyed>
      {(to) => (
        <div class="equation-check">
          <Show
            when={!call()}
            fallback={
              <>
                <p class="muted small" role="status">{t("intel.latex_asking", { model: to.model })}</p>
                <Button variant="quiet" onClick={stop}>{t("common.cancel")}</Button>
              </>
            }
          >
            <Show
              when={asking()}
              fallback={
                <Button variant="quiet" icon="eye" onClick={() => (agreed.has(key()) ? void check() : setAsking(true))}>
                  {t("intel.latex_ask", { model: to.model })}
                </Button>
              }
            >
              <p class="small">{to.server.on_this_computer ? t("intel.latex_consent_here", { model: to.model }) : t("intel.latex_consent", { server: to.server.name })}</p>
              <Button variant="quiet" onClick={() => setAsking(false)}>{t("intel.not_now")}</Button>
              <Button variant="primary" onClick={() => void check()}>{t(to.server.on_this_computer ? "intel.latex_check" : "intel.latex_send")}</Button>
            </Show>
          </Show>
          <Show when={error()}>
            <p class="error small">{error()}</p>
          </Show>
        </div>
      )}
    </Show>
  );
}
