// Help for a person who never set up an AI model: what it is, which way to take, how to get a key from
// each service, and what to do when it does not work. The same text as docs/guides/set-up-ai.md.
// Opened at the key it shows only how to get one. No service comes first: the person chooses.

import { Button, Dialog, Icon, type IconName, type MessageKey, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal } from "solid-js";

import { openExternal } from "../host";
import { HELP, type HelpEntry } from "./connect";
import { guideOpen, openSettings, setGuideOpen, setupAt } from "./settings-page";

const TROUBLE = ["key", "credit", "reach", "missing"] as const;
const WORDS = ["api", "key", "model", "address"] as const;

export function SetupGuide(): JSX.Element {
  const short = (): boolean => guideOpen() === "key";
  const close = (): void => void setGuideOpen(null);
  return (
    <Dialog
      size="lg"
      title={t(short() ? "guide.key_title" : "guide.title")}
      onCancel={close}
      actions={
        <>
          {/* The focus starts here: on a service it would look chosen. */}
          <Button data-autofocus onClick={close}>{t("common.close")}</Button>
          <Show when={!short()}>
            <Button variant="primary" onClick={() => (close(), setupAt() || openSettings("llm"))}>
              {t("guide.start")}
            </Button>
          </Show>
        </>
      }
    >
      <Show
        when={!short()}
        fallback={
          <div class="guide">
            <ServiceHelp />
          </div>
        }
      >
        <div class="guide">
          <p>{t("guide.lead")}</p>
          <h3>{t("guide.ways")}</h3>
          <div class="guide-ways">
            <Way icon="cloud" way="service" />
            <Way icon="laptop" way="here" />
          </div>
          <h3>{t("guide.steps")}</h3>
          <ServiceHelp />
          <p>{t("guide.then")}</p>
          <h3>{t("guide.trouble")}</h3>
          <ul>
            <For each={TROUBLE}>{(k) => <li>{t(`connect.why.${k}` as MessageKey)}</li>}</For>
          </ul>
          <h3>{t("guide.safe")}</h3>
          <p>{t("guide.safe_text")}</p>
          <h3>{t("guide.words")}</h3>
          <dl class="guide-words">
            <For each={WORDS}>
              {(w) => (
                <div>
                  <dt>{t(`guide.word.${w}` as MessageKey)}</dt>
                  <dd>{t(`guide.word.${w}_text` as MessageKey)}</dd>
                </div>
              )}
            </For>
          </dl>
        </div>
      </Show>
    </Dialog>
  );
}

const titleOf = (h: HelpEntry): string => h.name || t(h.id === "home" ? "connect.home" : "connect.other");

/** Every service with its page and its steps; one is open at a time. */
function ServiceHelp(): JSX.Element {
  const [open, setOpen] = createSignal<HelpEntry | null>(null);
  return (
    <>
      <p>{t("guide.steps_note")}</p>
      <div class="guide-services">
        <For each={HELP}>
          {(h) => (
            <button type="button" class="guide-service" data-service={h.id} aria-expanded={open() === h} onClick={() => setOpen(open() === h ? null : h)}>
              {titleOf(h)}
            </button>
          )}
        </For>
      </div>
      <Show when={open()} keyed>
        {(h) => (
          <div class="connect-how" role="region" aria-label={titleOf(h)}>
            <ol>
              <For each={Array.from({ length: h.steps }, (_, i) => i + 1)}>{(n) => <li>{t(`connect.steps.${h.text}.${n}` as MessageKey, { name: h.name })}</li>}</For>
            </ol>
            <Show when={h.page}>
              {(page) => (
                <>
                <Button icon="external-link" onClick={() => void openExternal(page())}>
                  {t(h.get === "program" ? "connect.get_program" : "connect.key_page", { name: h.name })}
                </Button>
                <small class="muted">{page()}</small>
                </>
              )}
            </Show>
          </div>
        )}
      </Show>
    </>
  );
}

function Way(p: { icon: IconName; way: "service" | "here" }): JSX.Element {
  return (
    <div class="guide-way">
      <Icon name={p.icon} size={18} />
      <strong>{t(`ai.way.${p.way}` as MessageKey)}</strong>
      <span class="muted">{t(`ai.way.${p.way}_text` as MessageKey)}</span>
    </div>
  );
}
