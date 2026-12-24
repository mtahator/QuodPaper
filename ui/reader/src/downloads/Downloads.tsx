// The list of model downloads: how far each is, with Stop, Continue and Delete. The same list is in
// Settings, in the last step of the setup and in the dialog of the status line.

import { Button, Dialog, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal, onMount } from "solid-js";

import { type Download, percent } from "./queue";
import { discardDownload, downloads, lookForUnfinished, resumeDownload, setDownloadsOpen, stopDownload } from "./state";

const size = (n: number): string => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.round(n / 1e6)} MB`);

function amount(d: Download): string {
  if (d.state === "done") return t("setup.ready.done");
  if (d.state === "waiting") return t("setup.ready.waiting");
  const here = d.total > 0 ? t("downloads.amount", { here: size(d.received), all: size(d.total), percent: percent(d) }) : size(d.received);
  return d.state === "stopped" ? `${t("downloads.stopped")} · ${here}` : here;
}

/** The downloads; the finished ones too with `done`. Nothing when there are none. */
export function DownloadList(props: { done?: boolean; title?: boolean }): JSX.Element {
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  onMount(() => void lookForUnfinished());
  const list = (): Download[] => downloads().filter((d) => props.done || d.state !== "done");
  const run = async (id: string, f: () => Promise<unknown>): Promise<void> => {
    setError(null);
    setBusy(id);
    try {
      await f();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };
  const ids = (): string[] => list().map((d) => d.id);
  return (
    <Show when={ids().length > 0}>
      <section class="downloads">
        <Show when={props.title}>
          <h3>{t("downloads.title")}</h3>
        </Show>
        <ul class="setup-jobs">
          <For each={ids()}>
            {(id) => {
              const d = (): Download => list().find((x) => x.id === id) ?? { id, label: "", received: 0, total: 0, state: "done" };
              const active = (): boolean => d().state === "running" || d().state === "waiting";
              return (
                <li class="setup-job" data-state={d().state}>
                  <div class="setup-job-head">
                    <span class="download-name">{d().label}</span>
                    <span class="muted">{amount(d())}</span>
                  </div>
                  <div class="setup-bar" role="progressbar" aria-label={d().label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={d().state === "done" ? 100 : percent(d())}>
                    <span style={{ "inline-size": `${d().state === "done" ? 100 : percent(d())}%` }} />
                  </div>
                  <Show when={d().state === "failed"}>
                    <p class="error">{t("setup.ready.failed", { error: d().error ?? "" })}</p>
                  </Show>
                  <Show when={d().state !== "done"}>
                    <div class="row download-actions">
                      <Show
                        when={active()}
                        fallback={
                          <Button icon="file-down" disabled={busy() === id} onClick={() => void resumeDownload(id)}>
                            {t("downloads.continue")}
                          </Button>
                        }
                      >
                        <Button icon="square" disabled={busy() === id} onClick={() => void run(id, () => stopDownload(id))}>
                          {t("downloads.stop")}
                        </Button>
                      </Show>
                      <Button icon="trash" variant="quiet" disabled={busy() === id} onClick={() => void run(id, () => discardDownload(id))}>
                        {t("downloads.discard")}
                      </Button>
                    </div>
                  </Show>
                </li>
              );
            }}
          </For>
        </ul>
        <Show when={error()}>
          <p class="error">{error()}</p>
        </Show>
      </section>
    </Show>
  );
}

/** The downloads on their own, from the status line. */
export function DownloadsDialog(): JSX.Element {
  const close = (): void => void setDownloadsOpen(false);
  return (
    <Dialog title={t("downloads.title")} onCancel={close} actions={<Button onClick={close}>{t("common.close")}</Button>}>
      <DownloadList done />
      <Show when={downloads().length === 0}>
        <p class="muted">{t("downloads.none")}</p>
      </Show>
      <p class="muted">{t("downloads.note")}</p>
    </Dialog>
  );
}
