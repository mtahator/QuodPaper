// Settings → Knowledge packs (design connections-2026-12-16 §16.5): the installed packs, add one
// from a folder the pack builder made, remove one.

import { Button, Icon, t } from "@electropaper/kit";
import { For, type JSX, Show, createResource, createSignal } from "solid-js";

import { pickFolder } from "../host";
import { installPack, packs, removePack } from "./state";

export function KnowledgePacks(): JSX.Element {
  const [list, { refetch }] = createResource(() => packs().catch(() => []));
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const run = async (id: string, f: () => Promise<unknown>): Promise<void> => {
    setError(null);
    setBusy(id);
    try {
      await f();
      await refetch();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };
  const add = async (): Promise<void> => {
    const folder = await pickFolder(t("packs.install"));
    if (folder) await run("install", () => installPack(folder));
  };
  return (
    <section>
      <h3>{t("packs.title")}</h3>
      <p class="muted">{t("packs.note")}</p>
      <Show when={list()?.length} fallback={<p class="muted">{t("packs.none")}</p>}>
        <ul class="model-list">
          <For each={list()}>
            {(p) => (
              <li class="model-row">
                <Icon name="book-open" size={16} />
                <div class="model-text">
                  <strong>{p.name}</strong>
                  <span class="muted">
                    {t("packs.size", { pages: p.pages, mb: Math.max(1, Math.round(p.bytes / 1e6)) })} · {p.version}
                  </span>
                </div>
                <Button icon="trash" disabled={busy() === p.id} onClick={() => void run(p.id, () => removePack(p.id))}>
                  {t("packs.remove")}
                </Button>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Button icon="folder" disabled={busy() === "install"} onClick={() => void add()}>
        {busy() === "install" ? t("packs.installing") : t("packs.install")}
      </Button>
      <Show when={error()}>
        <p class="error">{error()}</p>
      </Show>
    </section>
  );
}
