// The AI outline (P1.M7.UND.4, UI.3) and Quick Read (UND.5): short points, each with the paper's
// own words; a click goes to the passage and flashes it.

import type { AiOutline, Paper, QuickRead, QuotedPoint } from "@electropaper/bindings";
import { Button, Dialog, Skeleton, t } from "@electropaper/kit";
import { For, type JSX, Show, createSignal } from "solid-js";

import { bus } from "../host";
import { goToPlace } from "../shell/frame";
import { topOf } from "./reading";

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
        <span class="loc-chip">{t("explain.page_chip", { n: props.point.page })}</span>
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
  const [question, setQuestion] = createSignal("");
  const [asking, setAsking] = createSignal<string | null>(null);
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
      <form
        class="quick-ask"
        onSubmit={(e) => {
          e.preventDefault();
          if (question().trim()) setAsking(question().trim());
        }}
      >
        <input class="ep-input" type="search" aria-label={t("quick.ask")} placeholder={t("quick.ask")} value={question()} onInput={(e) => setQuestion(e.currentTarget.value)} />
        <Button type="submit" disabled={!question().trim()}>
          {t("quick.title")}
        </Button>
      </form>
      <Show
        when={outline()}
        fallback={
          <Show when={!busy()} fallback={<Skeleton lines={5} />}>
            <p class="muted small">{t("ai_outline.about")}</p>
            <Button variant="primary" icon="sparkles" onClick={() => void make(false)}>
              {t("ai_outline.make")}
            </Button>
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
      <Show when={asking()} keyed>
        {(q) => <QuickReadSheet paper={props.paper} question={q} onClose={() => setAsking(null)} onError={props.onError} />}
      </Show>
    </div>
  );
}

/** Quick Read of one paper for a question. */
export function QuickReadSheet(props: { paper: Paper; question: string; onClose: () => void; onError: (e: unknown) => void }): JSX.Element {
  const [read, setRead] = createSignal<QuickRead | null>(null);
  void bus("knowledge.quick_read", { paper: props.paper.id, question: props.question })
    .then(setRead)
    .catch((e) => (props.onError(e), props.onClose()));
  const List = (q: { title: string; points: QuotedPoint[] }): JSX.Element => (
    <Show when={q.points.length > 0}>
      <h4>{q.title}</h4>
      <ul>
        <For each={q.points}>{(p) => <Point paper={props.paper} point={p} onGo={props.onClose} />}</For>
      </ul>
    </Show>
  );
  return (
    <Dialog title={t("quick.title")} onCancel={props.onClose} actions={<Button onClick={props.onClose}>{t("common.close")}</Button>}>
      <div class="quick-read" aria-busy={!read()}>
        <p>
          <strong>{props.question}</strong>
        </p>
        <Show when={read()} fallback={<Skeleton lines={5} />}>
          {(r) => (
            <Show when={r().addressed} fallback={<p class="muted">{t("quick.not_addressed")}</p>}>
              <p>{r().overview}</p>
              <List title={t("quick.answers")} points={r().answers ?? []} />
              <List title={t("quick.approach")} points={r().approach ?? []} />
              <List title={t("quick.considerations")} points={r().considerations ?? []} />
              <p class="muted small">{t("ai_outline.by", { model: r().model ?? "" })}</p>
            </Show>
          )}
        </Show>
      </div>
    </Dialog>
  );
}
