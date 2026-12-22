// A selection in English (P1.M7.UI.2): the model's translation, by the selection, with the numbers
// it lost named so it is read with care.

import type { Translation } from "@quodpaper/bindings";
import { BusError } from "@quodpaper/bindings";
import { IconButton, Skeleton, t } from "@quodpaper/kit";
import { type JSX, Show, createSignal, onCleanup, onMount } from "solid-js";

import { bus, cancelCall } from "../host";

const W = 420;

export function TranslateCard(props: { paper: string; text: string; at: DOMRect; onClose: () => void }): JSX.Element {
  const [done, setDone] = createSignal<Translation | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  onMount(() => {
    const id = crypto.randomUUID();
    let waiting = true;
    void bus("understanding.translate", { text: props.text, paper: props.paper }, { id })
      .then(setDone)
      .catch((e) => setError(e instanceof BusError ? e.message : String(e)))
      .finally(() => (waiting = false));
    // Closed before the answer: the model stops working on it.
    onCleanup(() => waiting && void cancelCall(id));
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
      <Show when={!error()} fallback={<p class="muted">{error()}</p>}>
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
