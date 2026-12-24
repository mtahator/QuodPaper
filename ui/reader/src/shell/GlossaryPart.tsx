// The glossary of a paper (P1.M7.UND.2): what its abbreviations, terms and symbols stand for, where
// each meaning is from, and a field to correct an abbreviation (docs/design/meanings-2026-12-23.md).

import type { Glossary, GlossaryEntry, Paper } from "@quodpaper/bindings";
import { Button, type MessageKey, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal, onCleanup, onMount } from "solid-js";

import { bus } from "../host";
import { PlaceChip } from "./PlaceChip";

export function GlossaryPart(props: { paper: Paper; onError: (e: unknown) => void; onOpenAt: (page: number, y: number) => void }): JSX.Element {
  const [glossary, setGlossary] = createSignal<Glossary | null>(null);
  const [editing, setEditing] = createSignal<string | null>(null);
  let open = true;
  onCleanup(() => {
    open = false;
  });
  const load = async (): Promise<void> => {
    const g = await bus("understanding.glossary", { file: props.paper.file });
    if (open) setGlossary(g);
  };
  onMount(() => void load().catch(props.onError));

  /** Say what an abbreviation stands for here; without words, what the paper says counts again. */
  const say = async (short: string, long: string | null): Promise<void> => {
    setEditing(null);
    try {
      await bus("knowledge.set_meaning", { paper: props.paper.id, short, long });
      await load();
    } catch (e) {
      props.onError(e);
    }
  };

  const Field = (p: { entry: GlossaryEntry }): JSX.Element => {
    let input!: HTMLInputElement;
    const save = (): void => {
      const words = input.value.trim();
      if (words === p.entry.meaning) setEditing(null);
      else if (words) void say(p.entry.term, words);
    };
    return (
      <div class="glossary-edit">
        <input
          class="ep-input"
          maxLength={120}
          aria-label={t("glossary.meaning_of", { term: p.entry.term })}
          value={p.entry.meaning}
          ref={(el) => {
            input = el;
            queueMicrotask(() => (el.focus(), el.select()));
          }}
          onKeyDown={(e) => {
            if (e.key !== "Enter" && e.key !== "Escape") return;
            // The dialog stays open.
            e.preventDefault();
            e.stopPropagation();
            if (e.key === "Enter") save();
            else setEditing(null);
          }}
        />
        <Button variant="primary" onClick={save}>
          {t("common.save")}
        </Button>
        <Button variant="quiet" onClick={() => setEditing(null)}>
          {t("common.cancel")}
        </Button>
      </div>
    );
  };

  return (
    <Show when={(glossary()?.entries.length ?? 0) > 0}>
      <section class="glossary" aria-label={t("glossary.title")}>
        <h4>{t("glossary.title", { n: glossary()?.entries.length ?? 0 })}</h4>
        <dl class="glossary-list">
          <For each={glossary()?.entries}>
            {(e) => {
              const id = `${e.term}|${e.meaning}`;
              return (
                <>
                  <dt>
                    {e.term}
                    <span class="muted small"> · {t(`glossary.kind.${e.kind}` as MessageKey)}</span>
                  </dt>
                  <dd>
                    <Show when={editing() !== id} fallback={<Field entry={e} />}>
                      {e.meaning}
                      <PlaceChip page={e.page} onClick={() => props.onOpenAt(e.page, e.y)} />
                      <Show when={e.kind === "abbreviation"}>
                        <Show when={e.from !== "paper"}>
                          <span class="muted small">{t(e.from === "person" ? "glossary.from_you" : "glossary.from_topic")}</span>
                        </Show>
                        <Button variant="quiet" class="glossary-correct" aria-label={t("glossary.correct_term", { term: e.term })} onClick={() => setEditing(id)}>
                          {t("glossary.correct")}
                        </Button>
                        <Show when={e.from === "person"}>
                          <Button variant="quiet" class="glossary-correct" onClick={() => void say(e.term, null)}>
                            {t("glossary.undo")}
                          </Button>
                        </Show>
                      </Show>
                    </Show>
                  </dd>
                </>
              );
            }}
          </For>
        </dl>
      </section>
    </Show>
  );
}
