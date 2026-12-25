// A selection in English (P1.M7.UI.2): the model's translation, by the selection, with the numbers
// it lost named so it is read with care.

import type { BlobRef, Translation } from "@quodpaper/bindings";
import { IconButton, Skeleton, t, Popover } from "@quodpaper/kit";
import { type JSX, Show, createSignal, onCleanup, onMount } from "solid-js";

import { bus, cancelCall } from "../host";
import { createCall, needsModel } from "../shell/engine-call";
import { NoModel, why } from "../shell/NoModel";

const W = 420;

export function TranslateCard(props: { paper: string; file: BlobRef; page?: number; text: string; at: DOMRect; onClose: () => void }): JSX.Element {
  const [done, setDone] = createSignal<Translation | null>(null);
  const call = createCall(cancelCall);
  onMount(() => {
    void call
      .run((id) => bus("understanding.translate", { text: props.text, paper: props.paper, file: props.file, page: props.page }, { id }))
      .then((r) => r?.ok && setDone(r.value));
    // Closed before the answer: the model stops working on it.
    onCleanup(call.stop);
  });
  let box: HTMLDivElement | undefined;
  return (
    <Popover
      class="translate-card ep-card"
      role="dialog"
      aria-label={t("translate.title")}
      anchor={props.at}
      size={{ w: W, h: 160 }}
      sized
      where={{ prefer: ["below", "above"] }}
      dismiss={{ close: props.onClose, inside: (el) => !!box?.contains(el) }}
      ref={(el) => (box = el)}
    >
      <div class="translate-head">
        <strong>{t("translate.title")}</strong>
        <IconButton icon="x" size="sm" label={t("common.close")} onClick={props.onClose} />
      </div>
      <Show
        when={!call.error()}
        fallback={
          <div class="muted">
            <Show when={needsModel(call.error()?.kind ?? "")} fallback={<Show when={call.error()}>{(e) => <p>{why(e())}</p>}</Show>}>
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
              <Show when={!d().english}>
                <p class="muted small">{t("translate.by", { from: d().from, model: d().model })}</p>
              </Show>
            </>
          )}
        </Show>
      </Show>
    </Popover>
  );
}
