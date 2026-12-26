// Settings → About: which version this is, whether there is a newer one, what is new, and where the
// project is.

import { Button, Icon, IconButton, t } from "@quodpaper/kit";
import { type JSX, Show } from "solid-js";

import { openExternal } from "../host";
import { QuodMark } from "../shell/Setup";
import { RichText } from "../text/RichText";
import { copyText } from "../text/copy";
import { UpdateButtons, UpdateProblem, UpdateProgress } from "./UpdateParts";
import { changes, notesOf } from "./schedule";
import { automatic, look, phase, setAutomatic, update, version } from "./state";

const NOTES = import.meta.glob<string>("../../../../docs/releases/*.md", { query: "?raw", import: "default", eager: true });
const REPOSITORY = "https://github.com/mtahator/QuodPaper";
const LINKS = [
  ["about.website", "https://quodlab.dev"],
  ["about.source", REPOSITORY],
  ["about.report", `${REPOSITORY}/issues`],
  ["about.changelog", `${REPOSITORY}/blob/main/CHANGELOG.md`],
  ["about.licence", `${REPOSITORY}/blob/main/LICENSE`],
  ["about.notices", `${REPOSITORY}/blob/main/NOTICE`],
] as const;

export function About(): JSX.Element {
  const own = (): string => notesOf(version(), NOTES);
  return (
    <>
      <section class="about-product">
        <QuodMark size={56} />
        <div>
          <strong class="about-name">QuodPaper</strong>
          <div class="about-version">
            <span class="muted">{t("about.version", { version: version() })}</span>
            <IconButton icon="copy" label={t("about.copy_version")} onClick={() => copyText(`QuodPaper ${version()}`)} />
          </div>
          <p>{t("about.text")}</p>
        </div>
      </section>
      <section class="about-updates">
        <h3>{t("about.updates")}</h3>
        <Show
          when={update()}
          fallback={
            <div class="about-check">
              <Button icon="refresh" disabled={phase() === "looking"} onClick={() => void look()}>
                {t(phase() === "looking" ? "updates.looking" : "updates.look")}
              </Button>
              <Show when={phase() === "current"}>
                <span class="about-current" role="status">
                  <Icon name="circle-check" size={16} /> {t("updates.current")}
                </span>
              </Show>
            </div>
          }
        >
          {(u) => (
            <div class="about-new">
              <strong>{t("updates.ready", { version: u().version })}</strong>
              <p class="muted small">{t(u().installs ? "updates.ready_text" : "updates.ready_page")}</p>
              <UpdateProgress />
              <UpdateProblem />
              <div class="update-actions">
                <UpdateButtons />
              </div>
              <Show when={changes(u().notes)}>{(n) => <RichText class="about-notes" text={n()} still />}</Show>
            </div>
          )}
        </Show>
        <Show when={!update()}>
          <UpdateProblem />
        </Show>
        <label class="settings-row">
          <span>{t("about.automatic")}</span>
          <input type="checkbox" checked={automatic()} onChange={(e) => setAutomatic(e.currentTarget.checked)} />
        </label>
        <p class="muted small about-sent">
          <Icon name="cloud" size={16} /> <span>{t("about.sent")}</span>
        </p>
      </section>
      <Show when={own()}>
        {(n) => (
          <details class="about-own">
            <summary>{t("about.new_in", { version: version() })}</summary>
            <RichText class="about-notes" text={n()} still />
          </details>
        )}
      </Show>
      <section>
        <h3>{t("about.links")}</h3>
        <div class="about-links">
          {LINKS.map(([key, url]) => (
            <Button variant="quiet" icon="external-link" data-tip={url} onClick={() => void openExternal(url)}>
              {t(key)}
            </Button>
          ))}
        </div>
        <p class="muted small">{t("about.licence_text")}</p>
      </section>
    </>
  );
}
