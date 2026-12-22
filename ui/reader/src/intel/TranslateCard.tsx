// A selection in English (P1.M7.UI.2): the model's translation, by the selection, with the numbers
// it lost named so it is read with care.

import type { Translation } from "@quodpaper/bindings";
import { IconButton, Skeleton, t } from "@quodpaper/kit";
import { type JSX, Show, createSignal, onCleanup, onMount } from "solid-js";

import { bus, cancelCall } from "../host";
import { createCall, needsModel } from "../shell/engine-call";
import { NoModel } from "../shell/NoModel";

const W = 420;

export function TranslateCard(props: { paper: string; text: string; at: DOMRect; onClose: () => void }): JSX.Element {
  const [done, setDone] = createSignal<Translation | null>(null);
  const call = createCall(cancelCall);
  onMount(() => {
    void call
      .run((id) => bus("understanding.translate", { text: props.text, paper: props.paper }, { id }))
      .then((r) => r?.ok && setDone(r.value));
    // Closed before the answer: the model stops working on it.
    onCleanup(call.stop);
    const esc = (e: KeyboardEvent): void => {
      if (e.key === "Escape") props.onClose();
    };
    window.addEventListener("keydown", esc);
    onCleanup(() => window.removeEventListener("keydown", esc));
  });
  const left = Math.max(8, Math.min(window.innerWidth - W - 8, props.at.left + props.at.width / 2 - W / 2));
  const top = Math.min(window.innerHeight - 160, props.at.bottom + 8);
  return (
    <div class="translate-card ep-card" role="dialog" aria-label={t("translate.title")} style={{ left: `${left}px`, top: `${top}px`, width: `${W}px` }}>
      <div class="translate-head">
        <strong>{t("translate.title")}</strong>
        <IconButton icon="x" size="sm" label={t("common.close")} onClick={props.onClose} />
      </div>
      <Show
        when={!call.error()}
        fallback={
          <div class="muted">
            <Show when={needsModel(call.error()?.kind ?? "")} fallback={<p>{call.error()?.message}</p>}>
              <NoModel leave={props.onClose} />
            </Show>
          </div>
        }
      >
        <Show when={done()} fallback={<Skeleton lines={3} />}>
          {(d) => (
            <>
              <Show when={!d().english} fallback={<p class="muted">{t("translate.english_already")}</p>}>
                <p class="translate-text" lang="en">
                  {d().text}
                </p>
              </Show>
              <Show when={(d().lost_numbers ?? []).length > 0}>
                <p class="translate-warn small">{t("translate.lost_numbers", { numbers: (d().lost_numbers ?? []).join(", ") })}</p>
              </Show>
              <p class="muted small">{t("translate.by", { from: d().from, model: d().model })}</p>
            </>
          )}
        </Show>
      </Show>
    </div>
  );
}
