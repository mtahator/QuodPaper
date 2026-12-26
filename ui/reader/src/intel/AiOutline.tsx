// The AI outline (P1.M7.UND.4, UI.3): short points for each key section, each with the paper's own
// words; a click goes to the passage and flashes it. The outline is kept with the paper and shown
// again when the panel or the app opens. Quick Read (UND.5) is a chat mode.

import type { AiOutline, Paper, QuotedPoint } from "@quodpaper/bindings";
import { Button, Skeleton, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal, onMount } from "solid-js";

import { aiMissing } from "../assistant/explain";
import { bus } from "../host";
import { NoModel } from "../shell/NoModel";
import { goToPlace } from "../shell/frame";
import { topOf } from "./reading";
import { PlaceChip } from "../shell/PlaceChip";

/** One point: its words, the quote under it, and its page. */
function Point(props: { paper: Paper; point: QuotedPoint; onGo?: () => void }): JSX.Element {
  const go = (): void => {
    props.onGo?.();
    goToPlace(props.paper.id, props.point.page, topOf(props.point.quads ?? [], props.point.page));
  };
  return (
    <li class="quoted-point">
      <button type="button" class="quoted-go" onClick={go} title={props.point.quote}>
        <span>{props.point.text}</span>
        <PlaceChip page={props.point.page} />
      </button>
      <Show when={props.point.details}>
        <p class="small">{props.point.details}</p>
      </Show>
      <q class="muted small">{props.point.quote}</q>
    </li>
  );
}

export function AiOutlineView(props: { paper: Paper; onError: (e: unknown) => void }): JSX.Element {
  const [outline, setOutline] = createSignal<AiOutline | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [looked, setLooked] = createSignal(false);
  // The outline kept with the paper, if one was made: shown at once, nothing is asked.
  onMount(() => {
    void bus("knowledge.kept_outline", { paper: props.paper.id })
      .then((o) => o && setOutline(o))
      .catch(() => undefined)
      .finally(() => setLooked(true));
  });
  const make = async (fresh: boolean): Promise<void> => {
    setBusy(true);
    try {
      setOutline(await bus("knowledge.outline", { paper: props.paper.id, fresh }));
    } catch (e) {
      props.onError(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="ai-outline">
      <Show
        when={outline()}
        fallback={
          <Show when={!busy() && looked()} fallback={<Skeleton lines={5} />}>
            <p class="muted small">{t("ai_outline.about")}</p>
            <Show when={!aiMissing("reading")} fallback={<NoModel />}>
              <Button variant="primary" icon="sparkles" onClick={() => void make(false)}>
                {t("ai_outline.make")}
              </Button>
            </Show>
          </Show>
        }
      >
        {(o) => (
          <>
            <Show when={o().sections.length > 0} fallback={<p class="muted">{t("ai_outline.none")}</p>}>
              <For each={o().sections}>
                {(s) => (
                  <section class="ai-outline-section">
                    <h4>{s.title}</h4>
                    <ul>
                      <For each={s.bullets}>{(b) => <Point paper={props.paper} point={b} />}</For>
                    </ul>
                  </section>
                )}
              </For>
            </Show>
            <p class="muted small">
              {t("ai_outline.by", { model: o().model })}{" "}
              <Button variant="quiet" disabled={busy()} onClick={() => void make(true)}>
                {t("ai_outline.remake")}
              </Button>
            </p>
          </>
        )}
      </Show>
    </div>
  );
}
