// The chip that names a place in a paper ("p. 3"); with something to do, it goes there.

import { t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

export function PlaceChip(props: { page: number; label?: string; tip?: string; onClick?: () => void }): JSX.Element {
  const words = (): string => props.label ?? t("explain.page_chip", { n: props.page });
  return (
    <Show when={props.onClick} fallback={<span class="loc-chip">{words()}</span>}>
      <button type="button" class="loc-chip" data-tip={props.tip} onClick={() => props.onClick?.()}>
        {words()}
      </button>
    </Show>
  );
}
