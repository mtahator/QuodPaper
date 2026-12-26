// "A new version is ready": a small card in the corner, never over a dialog and never taking the
// focus. Update, What's new, Later.

import { Button, t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

import { QuodMark } from "../shell/Setup";
import { UpdateButtons, UpdateProblem, UpdateProgress, working } from "./UpdateParts";
import { putOff, update, whatIsNew } from "./state";

export function UpdateNotice(): JSX.Element {
  return (
    <Show when={update()}>
      {(u) => (
        <section class="update-notice" role="status" aria-label={t("updates.ready", { version: u().version })}>
          <div class="update-head">
            <QuodMark size={28} />
            <div>
              <strong>{t("updates.ready", { version: u().version })}</strong>
              <p class="muted small">{t(u().installs ? "updates.ready_text" : "updates.ready_page")}</p>
            </div>
          </div>
          <UpdateProgress />
          <UpdateProblem />
          <div class="update-actions">
            <UpdateButtons />
            <Show when={!working()}>
              <Button onClick={whatIsNew}>{t("updates.whats_new")}</Button>
              <Button variant="quiet" onClick={putOff}>
                {t("updates.later")}
              </Button>
            </Show>
          </div>
        </section>
      )}
    </Show>
  );
}
