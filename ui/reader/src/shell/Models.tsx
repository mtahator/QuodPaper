// Settings → AI model and the first-run setup: the three modes, and the models of the one that is
// on as cards. The choices are the engine's; this shows them.

import type { LlmModels, LlmRuns } from "@quodpaper/bindings";
import { Button, Icon, IconButton, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal } from "solid-js";

import { checking, type chooseModels } from "../assistant/explain";
import { EditModel } from "./EditModel";
import { Fault, fileSize, iconOf, shortName, StateDot, Tile, whereOf } from "./ModelState";
import { chatMenu, isOnline, MODES, modelsOf, type Offered, oneForAll, placeOf, seesPictures, standingOf, withChat } from "./where-models";

/** The three modes; each keeps its own choices, so changing the mode loses nothing. */
export function ModeCards(p: { runs: LlmRuns; disabled: boolean; onPick: (m: LlmRuns) => void }): JSX.Element {
  return (
    <div class="mode-cards" role="radiogroup" aria-label={t("ai.mode")}>
      <For each={MODES}>
        {(m) => (
          <label class="mode-card" data-mode={m.id}>
            <input type="radio" name="runs" value={m.id} checked={p.runs === m.id} aria-disabled={p.disabled} onChange={() => p.onPick(m.id)} />
            <Tile icon={m.icon} tint={m.id} />
            <span class="mode-text">
              <strong>{t(`ai.mode.${m.id}`)}</strong>
              <span class="muted">{t(`ai.mode.${m.id}_note`)}</span>
            </span>
            <Show when={p.runs === m.id}>
              <span class="mode-chosen">
                <Icon name="circle-check" size={16} />
              </span>
            </Show>
          </label>
        )}
      </For>
    </div>
  );
}

/** In *Local*: a model takes long to load, so one for all is quicker. */
export function OneModel(p: { all: LlmModels | null; disabled: boolean; onChoose: (i: Parameters<typeof chooseModels>[0]) => void }): JSX.Element {
  return (
    <div class="one-model">
      <span class="muted">{t("ai.one")}</span>
      <Show when={oneForAll(p.all)}>
        {(one) => (
          <span class="one-model-use">
            <Button disabled={p.disabled} aria-describedby="one-model-name" onClick={() => p.onChoose(one().choice)}>
              {t("ai.one_use")}
            </Button>
            <span class="muted small" id="one-model-name">{shortName(one().model)}</span>
          </span>
        )}
      </Show>
    </div>
  );
}

/** What is known of a model, in one line. */
function facts(m: Offered): string {
  const parts = [whereOf(m)];
  if (m.local) parts.push(fileSize(m.local.size));
  if (!isOnline(m)) parts.push(t("ai.fact.free"));
  if (seesPictures(m)) parts.push(t("ai.fact.pictures"));
  return parts.join(" · ");
}

/** The models of the mode: in *Hybrid* those online beside those here, else in two columns. */
export function ModelCards(p: { all: LlmModels | null; disabled: boolean; onChat: (chat: string[]) => void; /** Without the pencil, as in the setup. */ plain?: boolean; edit?: Editing | null; onEdit?: (e: Editing | null) => void }): JSX.Element {
  const models = (): Offered[] => modelsOf(p.all);
  const cards = (list: () => Offered[]): JSX.Element => (
    <ul class="ai-cards">
      {/* By name: the list is read again after every change, and the keys stay on their card. */}
      <For each={list().map((m) => m.to)}>
        {(to) => {
          const kept = models().find((m) => m.to === to)!;
          return <Card {...p} m={models().find((m) => m.to === to) ?? kept} />;
        }}
      </For>
    </ul>
  );
  return (
    <Show when={p.all?.runs === "hybrid"} fallback={cards(models)}>
      <div class="ai-sides">
        <For each={["online", "local"] as const}>
          {(side) => {
            const list = (): Offered[] => models().filter((m) => isOnline(m) === (side === "online"));
            return (
              <section class="ai-side" aria-label={t(`ai.side.${side}`)}>
                <h4>{t(`ai.side.${side}`)}</h4>
                <Show when={list().length > 0} fallback={<p class="ai-empty muted">{t(`ai.side.none_${side}`)}</p>}>
                  {cards(list)}
                </Show>
              </section>
            );
          }}
        </For>
      </div>
    </Show>
  );
}

/** The card whose panel is open; `mend`: opened by its "!". */
export interface Editing {
  to: string;
  mend: boolean;
}

function Card(p: { all: LlmModels | null; m: Offered; disabled: boolean; onChat: (chat: string[]) => void; plain?: boolean; edit?: Editing | null; onEdit?: (e: Editing | null) => void }): JSX.Element {
  let card!: HTMLLIElement;
  const name = (): string => shortName(p.m);
  const state = () => standingOf(p.m, checking());
  const on = (): boolean => chatMenu(p.all).some((m) => m.to === p.m.to);
  const editing = (): boolean => p.edit?.to === p.m.to;
  const close = (): void => {
    p.onEdit?.(null);
    // The keys go back to the pencil; after *Remove* the page takes them.
    queueMicrotask(() => card.isConnected && card.querySelector<HTMLElement>("[data-edit]")?.focus());
  };
  return (
    <>
      <li class="ai-card" data-model={p.m.name} data-editing={editing()} ref={card}>
        <Tile icon={iconOf(p.m)} tint={placeOf(p.m)} />
        <span class="ai-card-text">
          <strong title={p.m.name}>{name()}</strong>
          <span class="muted">{facts(p.m)}</span>
        </span>
        <Show when={!p.plain}>
          <IconButton icon="pencil" size="sm" data-edit="" label={t("ai.edit", { model: name() })} aria-expanded={editing()} onClick={() => (editing() ? close() : p.onEdit?.({ to: p.m.to, mend: false }))} />
        </Show>
        <span class="ai-card-foot">
          <span class="ai-card-state">
            <StateDot m={p.m} s={state()} />
            <Fault m={p.m} s={state()} onOpen={p.plain ? undefined : () => p.onEdit?.({ to: p.m.to, mend: true })} />
          </span>
          <label class="ai-chat">
            <input type="checkbox" aria-label={t("ai.chat.use", { model: name() })} checked={on()} disabled={p.disabled} onChange={(e) => p.onChat(withChat(p.all, p.m.to, e.currentTarget.checked))} />
            {t("ai.chat")}
          </label>
        </span>
      </li>
      <Show when={editing() ? `${p.edit?.mend}` : null} keyed>
        <li class="ai-card-edit">
          <EditModel model={p.m} server={p.m.server} mend={p.edit?.mend} onClose={close} />
        </li>
      </Show>
    </>
  );
}

/** Which card is open; kept by the page, so that what else shows a fault can open it. */
export const createEditing = () => createSignal<Editing | null>(null);
