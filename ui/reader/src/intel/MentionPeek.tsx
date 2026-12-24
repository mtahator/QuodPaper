// A mention that names several things ("Figs. 2B, 3 and 6B", "Figures 4–7") shows them one at a
// time with a strip of their numbers: arrows or ← / → step through them (plan 2026-12-12 A4b).
// A number outside this PDF (supplementary material) or past the paper's last one says so.

import type { DocObject, MentionTarget } from "@quodpaper/bindings";
import { Button, Card, IconButton, Skeleton, t } from "@quodpaper/kit";
import { For, type JSX, Show, createResource, createSignal, onCleanup, onMount } from "solid-js";

import { attachmentsOf, supplements } from "./attachments";
import { attachmentFor } from "./sheet";
import { type Peek, objectsOf, setPeek } from "./state";
import { isExtended, stepIndex, targetName } from "./targets";

type MentionPeekProps = {
  p: Extract<Peek, { kind: "mention" }>;
  /** Shows one object the way every popover does. */
  show: (object: DocObject) => JSX.Element;
  /** The paper the mention is in (for its supplementary files). */
  paper: string;
};

/** The word of a mention for a number on its own: "Figure", "Table", "Supplementary Data". */
function wordOf(kind: string, word: string): string {
  const k: Record<string, string> = {
    figure: t("intel.figure"),
    table: t("intel.table"),
    equation: t("intel.equation"),
    section: t("intel.section"),
    appendix: t("intel.appendix"),
    algorithm: t("intel.algorithm"),
  };
  return k[kind] ?? word;
}

export function MentionPeek(props: MentionPeekProps): JSX.Element {
  const m = props.p.mention;
  const targets = m.targets ?? [];
  const [index, setIndex] = createSignal(Math.min(props.p.index, Math.max(0, targets.length - 1)));
  const current = (): MentionTarget | undefined => targets[index()];
  const step = (by: number): void => {
    setIndex((i) => stepIndex(i, by, targets.length));
  };
  onMount(() => {
    const key = (e: KeyboardEvent): void => {
      if (targets.length < 2 || e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.target instanceof Element && e.target.closest("input, textarea, [contenteditable]")) return;
      if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
        e.preventDefault();
        e.stopPropagation();
        step(e.key === "ArrowRight" ? 1 : -1);
      }
    };
    window.addEventListener("keydown", key, true);
    onCleanup(() => window.removeEventListener("keydown", key, true));
  });
  const [object] = createResource(
    () => current()?.object ?? null,
    async (ref) => (await objectsOf(props.p.file, ref.page).catch(() => [])).find((o) => o.id === ref.id) ?? null,
  );
  const name = (x: MentionTarget): string => `${isExtended(x) ? "Extended Data " : ""}${wordOf(m.kind, m.word ?? "")} ${targetName(x)}`;

  return (
    <div class="mention-peek">
      <Show when={targets.length > 1}>
        <div class="peek-range" role="toolbar" aria-label={t("intel.targets", { n: targets.length })}>
          <IconButton icon="arrow-left" size="sm" label={t("intel.previous_target")} onClick={() => step(-1)} />
          <For each={targets}>
            {(x, i) => (
              <button
                type="button"
                class="peek-range-chip"
                classList={{ on: i() === index(), missing: !!x.missing || !x.object }}
                aria-pressed={i() === index()}
                title={x.missing ? t(x.missing === "supplementary" ? "intel.not_in_pdf" : "intel.not_in_paper", { what: name(x) }) : name(x)}
                onClick={() => setIndex(i())}
              >
                {targetName(x)}
              </button>
            )}
          </For>
          <IconButton icon="arrow-right" size="sm" label={t("intel.next_target")} onClick={() => step(1)} />
        </div>
      </Show>
      <Show when={current()} keyed>
        {(x) => (
          <Show
            when={x.object}
            fallback={
              <Card title={name(x)} icon="image" onClose={() => setPeek(null)} closeLabel={t("common.close")}>
                <p class="muted">
                  {x.missing === "supplementary"
                    ? t("intel.not_in_pdf", { what: name(x) })
                    : x.missing === "not_in_paper"
                      ? t("intel.not_in_paper", { what: name(x) })
                      : t("intel.not_found_yet", { what: name(x) })}
                </p>
                {/* An attached supplementary file that holds it (plan C7). */}
                <Show when={x.missing === "supplementary" && attachmentFor(name(x), attachmentsOf(props.paper))}>
                  {(hit) => (
                    <Button icon="file-plus" onClick={() => (setPeek(null), supplements.open(hit().file, hit().label))}>
                      {t("supplement.open_in", { name: hit().file.name })}
                    </Button>
                  )}
                </Show>
              </Card>
            }
          >
            <Show when={!object.loading} fallback={<Card title={name(x)} icon="image" onClose={() => setPeek(null)} closeLabel={t("common.close")}><Skeleton lines={4} /></Card>}>
              <Show when={object()} keyed fallback={<Card title={name(x)} icon="image" onClose={() => setPeek(null)} closeLabel={t("common.close")}><p class="muted">{t("intel.not_found_yet", { what: name(x) })}</p></Card>}>
                {(o) => props.show(o)}
              </Show>
            </Show>
          </Show>
        )}
      </Show>
    </div>
  );
}
