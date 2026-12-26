// What the notice and Settings → About share: how far an update is, why it did not work, and its
// buttons.

import { Button, t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

import { install, openPage, phase, problem, received, stopInstall, update } from "./state";

const mb = (n: number): number => Math.round(n / 1e6);

export const working = (): boolean => phase() === "downloading" || phase() === "installing";

export function UpdateProgress(): JSX.Element {
  const total = (): number => update()?.size ?? 0;
  const percent = (): number => (phase() === "installing" ? 100 : total() ? Math.min(100, Math.round((100 * received()) / total())) : 0);
  return (
    <Show when={working()}>
      <div class="update-progress" role="status">
        <div class="setup-bar" role="progressbar" aria-label={t("updates.downloading")} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent()}>
          <span style={{ "inline-size": `${percent()}%` }} />
        </div>
        <p class="muted small">{phase() === "installing" ? t("updates.installing") : t("updates.amount", { here: mb(received()), all: mb(total()) })}</p>
      </div>
    </Show>
  );
}

export function UpdateProblem(): JSX.Element {
  return (
    <Show when={problem()}>
      {(p) => (
        <p class="error update-problem" role="alert">
          {t(`updates.problem.${p()}`)}
        </p>
      )}
    </Show>
  );
}

/** Pressing Update again would end the same way. */
const hopeless = (): boolean => problem() === "not_signed" || problem() === "place";

/** Update, or get it from its page: always when the app cannot replace itself, and after a failure. */
export function UpdateButtons(): JSX.Element {
  return (
    <Show
      when={!working()}
      fallback={
        <Show when={phase() === "downloading"}>
          <Button onClick={() => void stopInstall()}>{t("common.cancel")}</Button>
        </Show>
      }
    >
      <Show
        when={update()?.installs && !hopeless()}
        fallback={
          <Button variant="primary" icon="external-link" onClick={() => void openPage()}>
            {t("updates.get")}
          </Button>
        }
      >
        <Button variant="primary" icon="file-down" onClick={() => void install()}>
          {t("updates.update")}
        </Button>
        <Show when={problem() && problem() !== "air_gapped"}>
          <Button icon="external-link" onClick={() => void openPage()}>
            {t("updates.get")}
          </Button>
        </Show>
      </Show>
    </Show>
  );
}
