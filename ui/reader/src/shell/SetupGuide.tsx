// The guide for a person who never set up an AI model: what it is, which way to take, the steps, and
// what to do when it does not work. The same text as docs/guides/set-up-ai.md.

import { Button, Dialog, Icon, type IconName, type MessageKey, t } from "@quodpaper/kit";
import { For, type JSX } from "solid-js";

import { SERVICES, SERVICE_IDS } from "./connect";
import { ServiceSteps } from "./ConnectService";
import { openSettings, setGuideOpen, setupAt } from "./settings-page";

const TROUBLE = ["key", "credit", "reach", "missing"] as const;
const WORDS = ["api", "key", "model", "address"] as const;

export function SetupGuide(): JSX.Element {
  const close = (): void => void setGuideOpen(false);
  return (
    <Dialog
      size="lg"
      title={t("guide.title")}
      onCancel={close}
      actions={
        <>
          <Button onClick={close}>{t("common.close")}</Button>
          <Button variant="primary" onClick={() => (close(), setupAt() || openSettings("llm"))}>
            {t("guide.start")}
          </Button>
        </>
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
        <p>{t("guide.steps_note")}</p>
        <For each={SERVICE_IDS}>
          {(s) => (
            <details class="guide-service">
              <summary>{SERVICES[s].name || t("connect.other")}</summary>
              <ServiceSteps service={s} />
            </details>
          )}
        </For>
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
    </Dialog>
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
