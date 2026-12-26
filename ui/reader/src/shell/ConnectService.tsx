// Connect a service in three small steps: which one, its key, its model. One part, used by Settings
// and by the first-run setup, so both ask the same things in the same words. It only asks: the calls
// are those of explain.ts, and what the model is then used for is `apply`.

import { Button, Icon, type MessageKey, RunDot, t } from "@quodpaper/kit";
import { For, type JSX, Match, Show, Switch, createEffect, createSignal, on, onCleanup } from "solid-js";

import { addServer, checkServerModel, modelsOfServer, offerServerModels, removeServer } from "../assistant/explain";
import { openExternal } from "../host";
import { network, setNetwork } from "../references/state";
import { SERVICES, SERVICE_IDS, type Service, canStillType, kindOf, modelToStart, modelsShown, nameOf, whyNot } from "./connect";
import { setGuideOpen } from "./settings-page";
import { KINDS } from "./where-models";

const STAGES = ["service", "key", "model"] as const;
type Stage = (typeof STAGES)[number] | "done";
/** More than this are found by typing a part of the name. */
const LISTED = 60;

export interface Connected {
  name: string;
  /** The system has no keyring: the key goes when the app closes. */
  keyForNow: boolean;
}

/** The service being connected now: it is not among the connected ones before it answered. */
const [unfinished, setUnfinished] = createSignal<string | null>(null);
export { unfinished };

export function ConnectService(p: {
  /** Ask which work the model does; without it, all of it. */
  askWork?: boolean;
  /** *Everything* is chosen beforehand; without it the person says which work goes there. */
  allWork?: boolean;
  apply: (server: string, model: string, kinds: string[]) => Promise<unknown>;
  connected?: Connected | null;
  onConnected?: (c: Connected) => void;
  /** Leave it: shown as *Cancel*, and as *Done* at the end. */
  onClose?: () => void;
}): JSX.Element {
  const [stage, setStage] = createSignal<Stage>(p.connected ? "done" : "service");
  const [service, setService] = createSignal<Service>("openai");
  const [address, setAddress] = createSignal("");
  const [key, setKey] = createSignal("");
  const [showKey, setShowKey] = createSignal(false);
  const [list, setList] = createSignal<string[]>([]);
  const [search, setSearch] = createSignal("");
  const [model, setModel] = createSignal("");
  const [all, setAll] = createSignal<boolean | null>(!p.askWork || p.allWork ? true : null);
  const [kinds, setKinds] = createSignal<string[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [done, setDone] = createSignal<Connected | null>(p.connected ?? null);
  const facts = () => SERVICES[service()];
  const title = (s: Service): string => SERVICES[s].name || t("connect.other");

  /** The server that has no model yet: taken away again when the person goes back or leaves. */
  let pending: string | null = null;
  let left = false;
  let keyForNow = false;
  const drop = async (): Promise<void> => {
    const id = pending;
    pending = null;
    if (id) await removeServer(id).catch(() => undefined);
    if (unfinished() === id) setUnfinished(null);
  };
  onCleanup(() => {
    left = true;
    void drop();
  });

  let box!: HTMLDivElement;
  // The button that was pressed goes away with its step: the keys go on at the next one's field.
  createEffect(on(stage, () => (box.querySelector<HTMLElement>(".connect-form > .setup-field input, .connect-key input, .connect-models input:checked, .connect-form [data-field=search], .connect-service, [type=submit], .connect-actions button")?.focus(), box.scrollIntoView({ block: "nearest" })), { defer: true }));

  const attempt = async (f: () => Promise<void>): Promise<void> => {
    if (busy()) return;
    setError(null);
    setBusy(true);
    try {
      await f();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setBusy(false);
    }
  };

  const pick = (s: Service): void => {
    setService(s);
    setAddress(SERVICES[s].address);
    setKey("");
    setShowKey(false);
    setError(null);
    setStage("key");
  };

  const back = (): void => {
    setError(null);
    if (stage() === "key") return void setStage("service");
    void drop();
    setStage("key");
  };

  const canFind = (): boolean => address().trim().length > 8 && (service() === "ollama" || service() === "compatible" || key().trim().length > 0);
  /** The key is tried by asking which models it opens. */
  const find = (): Promise<void> =>
    attempt(async () => {
      await drop();
      const s = await addServer({ kind: kindOf(service()), name: nameOf(service(), address().trim()), address: address().trim(), key: key().trim() || undefined });
      pending = s.id;
      setUnfinished(s.id);
      keyForNow = s.key_until_closed ?? false;
      if (left) return drop();
      let found: string[] = [];
      try {
        found = await modelsOfServer(s.id);
      } catch (e) {
        if (!canStillType(whyNot(String((e as Error).message ?? e)))) {
          await drop();
          throw e;
        }
      }
      setList(found);
      setSearch("");
      setModel(modelToStart(service(), found));
      setStage("model");
    });

  /** Next only when the model answered; else the person picks another one or goes back to the key. */
  const connect = (): Promise<void> =>
    attempt(async () => {
      const id = pending;
      const m = model().trim();
      if (!id || !m) return;
      await offerServerModels(id, [m]);
      const c = await checkServerModel(id, m);
      if (left) return;
      if (!c.ok) throw new Error(c.error || t("server.light.failed"));
      await p.apply(id, m, all() ? [...KINDS] : kinds());
      pending = null;
      setUnfinished(null);
      const now = { name: nameOf(service(), address().trim()), keyForNow };
      setKey("");
      setDone(now);
      setStage("done");
      p.onConnected?.(now);
    });

  const shown = (): string[] => modelsShown(list(), search());
  const submit = (f: () => Promise<void>) => (e: Event) => {
    e.preventDefault();
    void f();
  };

  return (
    <div class="connect" data-stage={stage()} ref={box}>
      <Show when={stage() !== "done"}>
        <ol class="connect-steps">
          <For each={STAGES}>
            {(s, i) => (
              <li aria-current={stage() === s ? "step" : undefined} data-state={STAGES.indexOf(stage() as (typeof STAGES)[number]) > i() ? "done" : stage() === s ? "now" : "next"}>
                <span class="connect-dot">{STAGES.indexOf(stage() as (typeof STAGES)[number]) > i() ? <Icon name="check" size={14} /> : i() + 1}</span>
                {t(`connect.step.${s}` as MessageKey)}
              </li>
            )}
          </For>
        </ol>
      </Show>
      <Show when={network().air_gapped}>
        <div class="connect-note" role="status">
          <Icon name="cloud-off" size={16} />
          <span>{t("connect.air_gapped")}</span>
          <Button onClick={() => void attempt(() => setNetwork({ air_gapped: false }))}>{t("connect.go_online")}</Button>
        </div>
      </Show>

      <Switch>
        <Match when={stage() === "service"}>
          <div class="connect-services">
            <For each={SERVICE_IDS}>
              {(s) => (
                <button type="button" class="connect-service" data-service={s} onClick={() => pick(s)}>
                  <span class="connect-service-text">
                    <strong>{title(s)}</strong>
                    <span class="muted">{t(`connect.about.${s}` as MessageKey)}</span>
                  </span>
                  <Icon name="chevron-right" size={16} />
                </button>
              )}
            </For>
          </div>
          <div class="connect-actions">
            <Button variant="quiet" icon="circle-help" onClick={() => setGuideOpen(true)}>
              {t("connect.which")}
            </Button>
            <Show when={p.onClose}>
              <Button onClick={() => p.onClose?.()}>{t("common.cancel")}</Button>
            </Show>
          </div>
        </Match>

        <Match when={stage() === "key"}>
          <form class="connect-form" onSubmit={submit(find)}>
            <ServiceSteps service={service()} />
            <Show when={service() === "compatible"}>
              <Field label={t("connect.address")} note={t("connect.address_note")}>
                <input class="ep-input" data-field="address" value={address()} spellcheck={false} onInput={(e) => setAddress(e.currentTarget.value)} />
              </Field>
            </Show>
            <Show when={service() !== "ollama"}>
              <div class="connect-key">
                <Field label={service() === "compatible" ? t("connect.key_optional") : t("connect.key")} note={t("connect.key_note")}>
                  <input class="ep-input" data-field="key" type={showKey() ? "text" : "password"} autocomplete="off" spellcheck={false} value={key()} onInput={(e) => setKey(e.currentTarget.value)} />
                </Field>
                <Button variant="quiet" icon={showKey() ? "eye-off" : "eye"} aria-pressed={showKey()} onClick={() => setShowKey(!showKey())}>
                  {showKey() ? t("connect.hide_key") : t("connect.show_key")}
                </Button>
              </div>
            </Show>
            <Show when={service() !== "compatible"}>
              <details class="connect-more">
                <summary>{t("connect.change_address")}</summary>
                <Field label={t("connect.address")}>
                  <input class="ep-input" data-field="address" value={address()} spellcheck={false} onInput={(e) => setAddress(e.currentTarget.value)} />
                </Field>
              </details>
            </Show>
            <Trouble error={error()} />
            <div class="connect-actions">
              <Button icon="arrow-left" disabled={busy()} onClick={back}>
                {t("setup.back")}
              </Button>
              <Button variant="primary" type="submit" disabled={busy() || !canFind()}>
                {busy() ? t("connect.finding") : t("connect.find")}
              </Button>
            </div>
          </form>
        </Match>

        <Match when={stage() === "model"}>
          <form class="connect-form" onSubmit={submit(connect)}>
            <Show
              when={list().length > 0}
              fallback={
                <Field label={t("server.model")} note={t("connect.type_note")}>
                  <input class="ep-input" data-field="model" placeholder={facts().model} spellcheck={false} value={model()} onInput={(e) => setModel(e.currentTarget.value)} />
                </Field>
              }
            >
              <p class="connect-lead">{t("connect.pick", { name: nameOf(service(), address().trim()) })}</p>
              <Show when={list().length > 8}>
                <input class="ep-input" data-field="search" aria-label={t("connect.search")} placeholder={t("connect.search")} value={search()} onInput={(e) => setSearch(e.currentTarget.value)} />
              </Show>
              <div class="connect-models" role="radiogroup" aria-label={t("connect.step.model")}>
                <For each={shown().slice(0, LISTED)}>
                  {(m) => (
                    <label class="connect-model">
                      <input type="radio" name="connect-model" value={m} checked={model() === m} onChange={() => setModel(m)} />
                      <span>{m}</span>
                      <Show when={m === modelToStart(service(), list())}>
                        <span class="connect-tag">{t("connect.start_with")}</span>
                      </Show>
                    </label>
                  )}
                </For>
                <Show when={shown().length === 0}>
                  <p class="muted">{t("connect.no_such")}</p>
                </Show>
                <Show when={shown().length > LISTED}>
                  <p class="muted">{t("connect.more", { n: shown().length - LISTED })}</p>
                </Show>
              </div>
            </Show>
            <Show when={p.askWork}>
              <fieldset class="connect-work">
                <legend>{t("connect.work")}</legend>
                <label>
                  <input type="radio" name="connect-work" checked={all() === true} onChange={() => setAll(true)} /> {t("connect.work_all")}
                </label>
                <label>
                  <input type="radio" name="connect-work" checked={all() === false} onChange={() => setAll(false)} /> {t("connect.work_some")}
                </label>
                <Show when={all() === false}>
                  <p class="muted">{t("connect.work_note")}</p>
                  <div class="server-model-kinds" role="group" aria-label={t("server.model_work")}>
                    <For each={KINDS}>
                      {(k) => (
                        <label class="chip-check">
                          <input type="checkbox" checked={kinds().includes(k)} onChange={(e) => setKinds(e.currentTarget.checked ? [...kinds(), k] : kinds().filter((x) => x !== k))} />
                          {t(`runs.kind.${k}` as MessageKey)}
                        </label>
                      )}
                    </For>
                  </div>
                </Show>
              </fieldset>
            </Show>
            <Trouble error={error()} />
            <div class="connect-actions">
              <Button icon="arrow-left" disabled={busy()} onClick={back}>
                {t("setup.back")}
              </Button>
              <Button variant="primary" type="submit" disabled={busy() || !model().trim() || (!all() && kinds().length === 0)}>
                {busy() ? t("connect.testing") : t("connect.connect")}
              </Button>
            </div>
          </form>
        </Match>

        <Match when={stage() === "done"}>
          <div class="connect-done" role="status">
            <p class="connect-ok">
              <RunDot state="ok" />
              <strong>{t("connect.done", { name: done()?.name ?? "" })}</strong>
            </p>
            <p class="muted">{t("connect.done_note")}</p>
            <Show when={done()?.keyForNow}>
              <p class="muted">{t("setup.ready.key_for_now")}</p>
            </Show>
          </div>
          <div class="connect-actions">
            <Button variant="quiet" onClick={() => setStage("service")}>
              {t("connect.another")}
            </Button>
            <Show when={p.onClose}>
              <Button variant="primary" onClick={() => p.onClose?.()}>
                {t("connect.close")}
              </Button>
            </Show>
          </div>
        </Match>
      </Switch>
    </div>
  );
}

/** How to get what the next field asks for, with the button that opens the right page. */
export function ServiceSteps(p: { service: Service }): JSX.Element {
  const facts = () => SERVICES[p.service];
  return (
    <div class="connect-how">
      <ol>
        <For each={Array.from({ length: facts().steps }, (_, i) => i + 1)}>{(n) => <li>{t(`connect.steps.${p.service}.${n}` as MessageKey)}</li>}</For>
      </ol>
      <Show when={facts().page}>
        {(page) => (
          <Button icon="external-link" onClick={() => void openExternal(page())}>
            {p.service === "ollama" ? t("connect.get_ollama") : t("connect.key_page", { name: facts().name })}
          </Button>
        )}
      </Show>
    </div>
  );
}

function Field(p: { label: string; note?: string; children: JSX.Element }): JSX.Element {
  return (
    <label class="setup-field">
      <span>{p.label}</span>
      {p.children}
      <Show when={p.note}>
        <small class="muted">{p.note}</small>
      </Show>
    </label>
  );
}

/** What went wrong and what to do, then the service's own words. */
export function Trouble(p: { error: string | null }): JSX.Element {
  return (
    <Show when={p.error}>
      {(e) => (
        <div class="connect-trouble" role="alert">
          <Icon name="circle-alert" size={16} />
          <span>
            <strong>{t(`connect.why.${whyNot(e())}` as MessageKey)}</strong>
            <small class="muted">{e()}</small>
          </span>
        </div>
      )}
    </Show>
  );
}
