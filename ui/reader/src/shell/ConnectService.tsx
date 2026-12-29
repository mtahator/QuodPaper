// Connect a service in three small steps: which way, its key, its model. One part, used by Settings
// and by the first-run setup, so both ask the same things in the same words. It only asks: the calls
// are those of explain.ts, and what the model is then used for is `apply`.

import { Button, Icon, type MessageKey, RunDot, t } from "@quodpaper/kit";
import type { LlmPortSeen, LlmServerKind } from "@quodpaper/bindings";
import { For, type JSX, Match, Show, Switch, createEffect, createSignal, on, onCleanup } from "solid-js";

import { addServer, checkServerModel, chooseModels, languageModels, lookForServers, modelsOfServer, offerServerModels, removeServer } from "../assistant/explain";
import { network, setNetwork } from "../references/state";
import { openExternal } from "../host";
import { EXAMPLE_ADDRESS, HERE, PROVIDERS, SERVICES, type Service, WAYS, type Way, canStillType, isHere, keyPage, kindOf, modelToStart, modelsShown, nameOf, whyNot } from "./connect";
import { HomeHelp, HomePlace, type HomeFields, emptyHome } from "./HomeServer";
import { USUAL_PORTS, answering, homeName, join, modelName, readPorts, whyNone } from "./home-server";
import { setGuideOpen } from "./settings-page";
import { PaperLimit, SendsPictures, WorkRows } from "./Work";
import { EQUATIONS, LIMITS, ROUTED } from "./where-models";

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
  /** Offer *Custom* beside *Everything*; without it the model does all the work. */
  askWork?: boolean;
  /** `kinds`: what the model does, or null for everything. */
  apply: (server: string, model: string, kinds: string[] | null) => Promise<unknown>;
  connected?: Connected | null;
  onConnected?: (c: Connected) => void;
  /** Leave it: shown as *Cancel*, and as *Done* at the end. */
  onClose?: () => void;
}): JSX.Element {
  const [stage, setStage] = createSignal<Stage>(p.connected ? "done" : "service");
  const [way, setWay] = createSignal<Way>("key");
  /** Null until a provider is chosen. */
  const [service, setService] = createSignal<Service | null>(null);
  /** *Continue* was pressed without a provider. */
  const [unchosen, setUnchosen] = createSignal(false);
  const [address, setAddress] = createSignal("");
  const [key, setKey] = createSignal("");
  const [showKey, setShowKey] = createSignal(false);
  const [list, setList] = createSignal<string[]>([]);
  const [search, setSearch] = createSignal("");
  const [model, setModel] = createSignal("");
  const [all, setAll] = createSignal(true);
  const [kinds, setKinds] = createSignal<string[]>([...ROUTED]);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [done, setDone] = createSignal<Connected | null>(p.connected ?? null);
  const [home, setHomeAll] = createSignal<HomeFields>(emptyHome());
  const setHome = (h: Partial<HomeFields>): void => void setHomeAll({ ...home(), ...h });
  /** The name of the server that is being connected. */
  const [named, setNamed] = createSignal("");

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
  createEffect(on(stage, () => (box.querySelector<HTMLElement>(".connect-form > .setup-field :is(input, select), .home-place input, .connect-key input, .connect-models input:checked, .connect-form [data-field=search], .connect-service, [type=submit], .connect-actions button")?.focus(), box.scrollIntoView({ block: "nearest" })), { defer: true }));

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

  const goWay = (w: Way): void => {
    setWay(w);
    setKey("");
    setShowKey(false);
    setHomeAll(emptyHome());
    pick(w === "key" ? null : w === "home" ? "home" : HERE[0]);
    setStage("key");
  };

  const pick = (s: Service | null): void => {
    // A key belongs to one provider: it is never tried at the next one.
    if (service()) setKey("");
    setService(s);
    setAddress(s ? SERVICES[s].address : "");
    setUnchosen(false);
    setError(null);
  };

  const back = (): void => {
    setError(null);
    if (stage() === "key") return void setStage("service");
    void drop();
    setStage("key");
  };

  const canFind = (): boolean =>
    // Without a provider the button says what is missing.
    !service() ? true : service() === "home" ? address().trim().length > 0 && home().trusted && (!home().overlay || home().overlayYes) && !home().differ : address().trim().length > 8 && (isHere(service()) || service() === "other" || key().trim().length > 0);
  /** The key is tried by asking which models it opens. */
  const find = async (): Promise<void> => {
    const s = service();
    if (!s) {
      setUnchosen(true);
      return field("provider");
    }
    await attempt(() => (s === "home" ? findHome() : open({ kind: kindOf(s), name: nameOf(s, address().trim()), address: address().trim() })));
  };

  const field = (name: string): void => void queueMicrotask(() => box.querySelector<HTMLElement>(`[data-field=${name}]`)?.focus());

  /** The port of the address goes to its own field; the person is asked when the two differ. */
  const settle = (): boolean => {
    const j = join(address(), home().ports);
    setAddress(j.address);
    setHome({ ports: j.ports, differ: j.differ });
    return !j.differ;
  };

  /** A program is looked for at the ports of that one computer, without the key. */
  const findHome = async (): Promise<void> => {
    if (!settle()) return;
    const read = readPorts(home().ports);
    setHome({ several: [], none: null, wrong: "wrong" in read ? read.wrong : null, needsKey: "" });
    if ("wrong" in read) return field("port");
    await drop();
    let seen: LlmPortSeen[];
    try {
      seen = await lookForServers({ address: address().trim(), ports: read.ports, trusted: home().trusted, overlay: home().overlayYes });
    } catch (e) {
      if (whyNot(String((e as Error).message ?? e)) === "overlay") return setHome({ overlay: true });
      throw e;
    }
    if (left) return;
    const found = answering(seen);
    if (found.length === 0) {
      setHome({ none: { why: whyNone(seen), ports: (read.ports.length > 0 ? read.ports : [...USUAL_PORTS]).join(", ") } });
      return field("port");
    }
    if (found.length > 1) return setHome({ several: found });
    await openHome(found[0]!);
  };

  const openHome = async (p: LlmPortSeen): Promise<void> => {
    const name = homeName(p.program, p.address);
    setHome({ several: [], ports: String(p.port), open: p.state === "open" });
    if (p.state === "key" && !key().trim()) {
      setHome({ needsKey: name });
      return field("key");
    }
    await open({ kind: p.kind, name, address: p.address });
  };

  const open = async (i: { kind: LlmServerKind; name: string; address: string }): Promise<void> => {
    await drop();
    setNamed(i.name);
    const s = await addServer({ ...i, key: key().trim() || undefined, trusted: service() === "home" && home().trusted, overlay: home().overlayYes });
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
    setModel(start());
    setStage("model");
  };

  /** Next only when the model answered; else the person picks another one or goes back to the key. */
  const connect = (): Promise<void> =>
    attempt(async () => {
      const id = pending;
      const m = model().trim();
      if (!id || !m) return;
      await offerServerModels(id, [m]);
      const c = await checkServerModel(id, m);
      if (left) return;
      if (!c.ok) {
        const why = c.error || t("server.light.failed");
        // Some servers list their models to everyone and ask for the key only now.
        if (whyNot(why) === "key") {
          await drop();
          setStage("key");
          field("key");
        }
        throw new Error(why);
      }
      await p.apply(id, m, all() ? null : kinds());
      pending = null;
      setUnfinished(null);
      const now = { name: named(), keyForNow };
      setKey("");
      setDone(now);
      setStage("done");
      p.onConnected?.(now);
    });

  /** The model offered for a start. */
  const start = (): string => modelToStart(service() ?? "other", list());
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
            <For each={WAYS}>
              {(w) => (
                <button type="button" class="connect-service" data-way={w.id} onClick={() => goWay(w.id)}>
                  <Icon name={w.icon} size={18} />
                  <span class="connect-service-text">
                    <strong>{t(`connect.way.${w.id}` as MessageKey)}</strong>
                    <span class="muted">{t(`connect.about.${w.id}` as MessageKey)}</span>
                  </span>
                  <Icon name="chevron-right" size={16} />
                </button>
              )}
            </For>
          </div>
          <div class="connect-actions">
            <Button variant="quiet" icon="circle-help" onClick={() => setGuideOpen("all")}>
              {t("connect.which")}
            </Button>
            <Show when={p.onClose}>
              <Button onClick={() => p.onClose?.()}>{t("common.cancel")}</Button>
            </Show>
          </div>
        </Match>

        <Match when={stage() === "key"}>
          <form class="connect-form" onSubmit={submit(find)}>
            <Show when={way() === "key"}>
              <Field label={t("connect.provider")}>
                <select class="ep-select" data-field="provider" value={service() ?? ""} aria-invalid={unchosen()} aria-describedby={unchosen() ? "connect-unchosen" : undefined} onChange={(e) => pick(e.currentTarget.value as Service)}>
                  <option value="" disabled>{t("connect.choose_provider")}</option>
                  <For each={PROVIDERS}>{(s) => <option value={s}>{SERVICES[s].label || SERVICES[s].name || t("connect.other")}</option>}</For>
                </select>
              </Field>
              <Show when={unchosen()}>
                <p id="connect-unchosen" class="error" role="alert">{t("connect.unchosen")}</p>
              </Show>
            </Show>
            <Show when={way() === "here"}>
              <Field label={t("connect.program")}>
                <select class="ep-select" data-field="program" value={service() ?? ""} onChange={(e) => pick(e.currentTarget.value as Service)}>
                  <For each={HERE}>{(s) => <option value={s}>{SERVICES[s].name}</option>}</For>
                </select>
              </Field>
              <p>{t(`connect.ready.${service()}` as MessageKey)}</p>
            </Show>
            <Show when={service() === "other"}>
              <Field label={t("connect.link")} note={t("connect.link_note")}>
                <input class="ep-input" data-field="address" placeholder={EXAMPLE_ADDRESS} value={address()} spellcheck={false} onInput={(e) => setAddress(e.currentTarget.value)} />
              </Field>
            </Show>
            <Show when={service() === "home"}>
              <HomePlace address={address()} onAddress={setAddress} home={home()} set={setHome} settle={settle} onPick={(x) => void attempt(() => openHome(x))} />
            </Show>
            <Show when={way() !== "here"}>
              <div class="connect-key">
                <Field label={service() === "home" ? t("home.key") : service() === "other" ? t("connect.key_optional") : t("connect.key")} note={service() === "home" ? (home().needsKey ? t("home.needs_key", { name: home().needsKey }) : t("home.key_note")) : t("connect.key_note")}>
                  <input class="ep-input" data-field="key" type={showKey() ? "text" : "password"} autocomplete="off" spellcheck={false} value={key()} onInput={(e) => setKey(e.currentTarget.value)} />
                </Field>
                <Button variant="quiet" icon={showKey() ? "eye-off" : "eye"} aria-pressed={showKey()} onClick={() => setShowKey(!showKey())}>
                  {showKey() ? t("connect.hide_key") : t("connect.show_key")}
                </Button>
                <Show when={keyPage(service())}>
                  {(page) => (
                    <Button variant="quiet" icon="external-link" title={page()} data-get-key onClick={() => void openExternal(page())}>
                      {t("connect.get_key")}
                    </Button>
                  )}
                </Show>
              </div>
            </Show>
            <Show when={service() === "home"}>
              <HomeHelp onKey={(k) => (setKey(k), setShowKey(true))} />
            </Show>
            <Show when={way() === "here"}>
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
              <Button variant="quiet" icon="circle-help" onClick={() => setGuideOpen("key")}>
                {t("guide.open")}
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
                  <input class="ep-input" data-field="model" placeholder={SERVICES[service() ?? "other"].model || SERVICES.other.model} spellcheck={false} value={model()} onInput={(e) => setModel(e.currentTarget.value)} />
                </Field>
              }
            >
              <p class="connect-lead">{t("connect.pick", { name: named() })}</p>
              <Show when={service() === "home" && home().open}>
                <p class="connect-note" role="status">
                  <Icon name="circle-alert" size={16} />
                  <span>{t("home.open")}</span>
                </p>
              </Show>
              <Show when={list().length > 8}>
                <input class="ep-input" data-field="search" aria-label={t("connect.search")} placeholder={t("connect.search")} value={search()} onInput={(e) => setSearch(e.currentTarget.value)} />
              </Show>
              <div class="connect-models" role="radiogroup" aria-label={t("connect.step.model")}>
                <For each={shown().slice(0, LISTED)}>
                  {(m) => (
                    <label class="connect-model">
                      <input type="radio" name="connect-model" value={m} checked={model() === m} onChange={() => setModel(m)} />
                      <span title={m}>{modelName(m)}</span>
                      <Show when={m === start()}>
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
                  <input type="radio" name="connect-work" value="all" checked={all()} onChange={() => setAll(true)} /> {t("connect.work_all")}
                </label>
                <label>
                  <input type="radio" name="connect-work" value="custom" checked={!all()} onChange={() => setAll(false)} /> {t("connect.work_some")}
                </label>
                <Show when={!all()}>
                  <WorkRows
                    to={(k) => (kinds().includes(k) ? model() : null)}
                    models={[]}
                    off={() => t("runs.stays")}
                    onSwitch={(k, on) => setKinds(on ? [...kinds(), k] : kinds().filter((x) => x !== k))}
                  />
                  <PaperLimit limit={languageModels()?.paper_limit ?? LIMITS.normal} own onChange={(n) => void attempt(() => chooseModels({ paper_limit: n }))} />
                </Show>
              </fieldset>
            </Show>
            <Show when={all() || kinds().includes(EQUATIONS)}>
              <SendsPictures />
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

export function Field(p: { label: string; note?: string; children: JSX.Element }): JSX.Element {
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
