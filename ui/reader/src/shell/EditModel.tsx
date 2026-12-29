// The panel behind the pencil of a model, and of a server in *More settings*: what is wrong and what
// puts it right, its name and address, its key, a test, and taking it off the list. A kept key is
// never shown, and the engine never sends it to another address.

import type { LlmServer } from "@quodpaper/bindings";
import { Button, dismissable, Icon, type MessageKey, showToast, t } from "@quodpaper/kit";
import { type JSX, Show, createSignal, onCleanup, onMount } from "solid-js";

import { changeServer, checkServerModel, checking, chooseModels, languageModels, offerServerModels, removeServer } from "../assistant/explain";
import { openExternal } from "../host";
import { Field, Trouble } from "./ConnectService";
import { billingPage, providerAt, whyNot } from "./connect";
import { join, readPorts, splitPort, type Wrong } from "./home-server";
import { fileSize, sayState, shortName } from "./ModelState";
import { faulty, isNear, type Offered, standingOf, type Work, worksOf } from "./where-models";

const work = (kinds: Work[]): string => kinds.map((k) => t(`runs.kind.${k}`)).join(", ");

export function EditModel(p: {
  /** The model that was pressed; without it the panel is of the whole server. */
  model?: Offered;
  server?: LlmServer;
  /** Opened by the "!": the keys go to what puts it right. */
  mend?: boolean;
  onClose: () => void;
}): JSX.Element {
  let box!: HTMLDivElement;
  onMount(() => {
    // Esc closes the panel alone, not Settings behind it; also when the button that had the keys is gone.
    onCleanup(dismissable({ close: () => p.onClose(), escape: "take" }));
    const first = (p.mend && box.querySelector<HTMLElement>(".edit-fault button, [data-field=key]")) || box.querySelector<HTMLElement>("input, button");
    first?.focus({ preventScroll: true });
    box.scrollIntoView({ block: "nearest" });
  });
  return (
    <div
      class="edit-model"
      role="group"
      aria-label={t("ai.edit", { model: p.model ? shortName(p.model) : (p.server?.name ?? "") })}
      ref={box}
    >
      <Show when={p.server} fallback={<LocalModel model={p.model!} onClose={p.onClose} />}>
        {(s) => <Served server={s()} model={p.model} mend={!!p.mend} onClose={p.onClose} />}
      </Show>
    </div>
  );
}

function LocalModel(p: { model: Offered; onClose: () => void }): JSX.Element {
  const m = (): Offered => p.model;
  const remove = async (): Promise<void> => {
    await chooseModels({ hidden: [...(languageModels()?.hidden ?? []), m().local!.id] });
  };
  return (
    <>
      <Show when={m().local?.problem}>
        <div class="edit-fault">
          <Icon name="circle-alert" size={16} />
          <span>{sayState(m(), standingOf(m()))}</span>
        </div>
      </Show>
      <dl class="edit-facts">
        <dt>{t("edit.size")}</dt>
        <dd>{fileSize(m().local?.size ?? 0)}</dd>
        <dt>{t("edit.file")}</dt>
        <dd>{m().local?.file}</dd>
      </dl>
      <Remove name={shortName(m())} works={worksOf(languageModels(), m().to)} note={t("edit.remove_file")} remove={remove} onClose={p.onClose} />
    </>
  );
}

function Served(p: { server: LlmServer; model?: Offered; mend: boolean; onClose: () => void }): JSX.Element {
  const s = (): LlmServer => p.server;
  const near = (): boolean => isNear(s());
  /** The address of a provider the app knows stays as it is. */
  const own = (): boolean => near() || providerAt(s().address) === null;
  const at = near() ? splitPort(p.server.address) : { address: p.server.address, port: null };
  const state = () => (p.model ? standingOf(p.model, checking()) : null);

  const [name, setName] = createSignal(p.server.name);
  const [address, setAddress] = createSignal(at.address);
  const [port, setPort] = createSignal(at.port ?? "");
  const [key, setKey] = createSignal("");
  const [typing, setTyping] = createSignal(p.mend && state()?.state === "key");
  const [noKey, setNoKey] = createSignal(false);
  const [trusted, setTrusted] = createSignal(false);
  const [overlay, setOverlay] = createSignal(false);
  const [wrong, setWrong] = createSignal<Wrong | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal<"save" | "test" | null>(null);
  let keyField: HTMLInputElement | undefined;

  const moved = (): boolean => address().trim() !== at.address || port().trim() !== (at.port ?? "");
  /** A kept key belongs to its address: another one needs it typed again, or none. */
  const asksKey = (): boolean => moved() && !!s().has_key;
  const canSave = (): boolean => !busy() && name().trim() !== "" && address().trim() !== "" && (!asksKey() || noKey() || key().trim() !== "") && (moved() || key().trim() !== "" || noKey() || trusted() || overlay() || name().trim() !== s().name);

  /** The address of both fields; null when they do not make one. */
  const whole = (): string | null => {
    if (!moved()) return s().address;
    if (!near()) return address().trim();
    const j = join(address(), port());
    const read = readPorts(j.differ ? "x" : j.ports);
    if ("wrong" in read || read.ports.length > 1) {
      setWrong("wrong" in read ? read.wrong : "digits");
      return null;
    }
    const m = /^(https?:\/\/)?([^/]*)(.*)$/i.exec(j.address)!;
    return `${m[1] || "http://"}${m[2]}${read.ports.length > 0 ? `:${read.ports[0]}` : ""}${m[3]}`;
  };
  const attempt = async (what: "save" | "test", f: () => Promise<unknown>): Promise<void> => {
    if (busy()) return;
    setError(null);
    setBusy(what);
    try {
      await f();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setBusy(null);
    }
  };
  const save = (e?: Event): void => {
    e?.preventDefault();
    if (!canSave()) return;
    setWrong(null);
    const to = whole();
    if (to === null) return;
    void attempt("save", async () => {
      await changeServer({ id: s().id, name: name().trim(), address: moved() ? to : undefined, key: noKey() ? "" : key().trim() || undefined, trusted: trusted(), overlay: overlay() });
      showToast(t("home.saved"));
      p.onClose();
    });
  };
  const test = (): void => {
    const m = p.model?.model ?? s().models?.[0];
    if (m) void attempt("test", () => checkServerModel(s().id, m));
  };
  const typeKey = (): void => {
    setTyping(true);
    setNoKey(false);
    queueMicrotask(() => keyField?.focus());
  };
  const sharers = (): number => s().models?.length ?? 0;
  const works = (): Work[] => {
    const all = languageModels();
    if (p.model) return worksOf(all, p.model.to);
    return [...new Set((s().models ?? []).flatMap((m) => worksOf(all, `${s().id}/${m}`)))];
  };
  const remove = async (): Promise<void> => {
    const rest = (s().models ?? []).filter((m) => m !== p.model?.model);
    await (p.model && rest.length > 0 ? offerServerModels(s().id, rest) : removeServer(s().id));
  };

  return (
    <form class="edit-form" onSubmit={save}>
      <Show when={state() && faulty(state()!) && p.model ? state() : null}>
        {(st) => (
          <div class="edit-fault" data-state={st().state}>
            <Icon name="circle-alert" size={16} />
            <span>
              {sayState(p.model!, st())}
              <Show when={st().error && st().why !== "other"}>
                <small class="muted">{st().error}</small>
              </Show>
            </span>
            <span class="edit-mend">
              <Show when={st().state === "key"}>
                <Button onClick={typeKey}>{t("edit.change_key")}</Button>
              </Show>
              <Show when={st().state === "credit" && billingPage(s().address)}>
                {(page) => (
                  <Button icon="external-link" title={page()} onClick={() => void openExternal(page())}>
                    {t("edit.billing")}
                  </Button>
                )}
              </Show>
              <Show when={st().state !== "key"}>
                <Button disabled={!!busy()} onClick={test}>
                  {t("edit.again")}
                </Button>
              </Show>
            </span>
          </div>
        )}
      </Show>

      <div class="edit-fields">
        <Field label={t("server.name")}>
          <input class="ep-input" data-field="name" value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        </Field>
        <Show when={own()}>
          <Field label={t("connect.address")}>
            <input class="ep-input" data-field="address" spellcheck={false} value={address()} onInput={(e) => setAddress(e.currentTarget.value)} />
          </Field>
        </Show>
        <Show when={near()}>
          <Field label={t("home.port")}>
            <input class="ep-input" data-field="port" inputmode="numeric" aria-invalid={!!wrong()} value={port()} onInput={(e) => (setPort(e.currentTarget.value), setWrong(null))} />
            <Show when={wrong()}>
              {(w) => (
                <small class="error" role="alert">
                  {t(`home.port.${w()}` as MessageKey)}
                </small>
              )}
            </Show>
          </Field>
        </Show>
      </div>

      <div class="edit-key">
        <Show
          when={typing() || asksKey()}
          fallback={
            <>
              <Icon name="key" size={16} />
              <span>
                {t(s().has_key ? "edit.key_kept" : "edit.no_key")}
                <Show when={s().has_key && sharers() > 1}>
                  <span class="muted"> · {t("edit.used_by", { n: sharers() })}</span>
                </Show>
              </span>
              <Button variant="quiet" onClick={typeKey}>
                {t(s().has_key ? "edit.change_key" : "edit.add_key")}
              </Button>
            </>
          }
        >
          <Field label={t("edit.new_key")} note={asksKey() ? t("edit.key_moves") : `${s().has_key ? t("edit.key_note") : t("connect.key_note")}${sharers() > 1 ? ` ${t("edit.used_by", { n: sharers() })}.` : ""}`}>
            <input class="ep-input" data-field="key" type="password" autocomplete="off" spellcheck={false} disabled={noKey()} value={key()} ref={keyField} onInput={(e) => setKey(e.currentTarget.value)} />
          </Field>
          <Show when={s().has_key && own()}>
            <label class="home-trust">
              <input type="checkbox" data-field="no-key" checked={noKey()} onChange={(e) => (setNoKey(e.currentTarget.checked), setKey(""))} />
              <span>{t("home.no_key")}</span>
            </label>
          </Show>
        </Show>
      </div>

      <Show when={s().at_home}>
        <label class="home-trust">
          <input type="checkbox" data-field="trust" checked={trusted()} onChange={(e) => setTrusted(e.currentTarget.checked)} />
          <span>{t("home.trust")}</span>
        </label>
        <Show when={overlay() || (error() && whyNot(error()!) === "overlay")}>
          <label class="home-trust">
            <input type="checkbox" data-field="overlay" checked={overlay()} onChange={(e) => setOverlay(e.currentTarget.checked)} />
            <span>{t("home.trust_overlay")}</span>
          </label>
        </Show>
      </Show>
      <Trouble error={error()} />
      <Show when={error() && key().trim() && s().has_key}>
        <p class="muted">{t("edit.key_stays")}</p>
      </Show>

      <Remove
        name={p.model ? shortName(p.model) : s().name}
        works={works()}
        note={!p.model || sharers() < 2 ? t(s().has_key ? "edit.remove_server_key" : "edit.remove_server") : undefined}
        remove={remove}
        onClose={p.onClose}
      >
        <Show when={p.model}>
          <Button variant="quiet" disabled={!!busy()} onClick={test}>
            {t(busy() === "test" || state()?.state === "testing" ? "ai.state.testing" : "edit.test")}
          </Button>
        </Show>
        <span class="grow" />
        <Button onClick={() => p.onClose()}>{t("common.cancel")}</Button>
        <Button variant="primary" type="submit" disabled={!canSave()}>
          {t(busy() === "save" ? "connect.finding" : "common.save")}
        </Button>
      </Remove>
    </form>
  );
}

/** The last row: *Remove*, which asks once and names the work that loses its model, and the other buttons. */
function Remove(p: { name: string; works: Work[]; note?: string; remove: () => Promise<unknown>; onClose: () => void; children?: JSX.Element }): JSX.Element {
  const [asks, setAsks] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const yes = async (): Promise<void> => {
    try {
      await p.remove();
      p.onClose();
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };
  return (
    <Show
      when={asks()}
      fallback={
        <div class="edit-actions">
          <Button variant="danger" onClick={() => setAsks(true)}>
            {t("edit.remove")}
          </Button>
          <Show when={p.children} fallback={<><span class="grow" /><Button onClick={() => p.onClose()}>{t("common.close")}</Button></>}>
            {p.children}
          </Show>
        </div>
      }
    >
      <div class="edit-ask" role="alert">
        <span>
          <strong>{t("edit.remove_ask", { model: p.name })}</strong> <Show when={p.works.length > 0}>{t("edit.remove_work", { work: work(p.works) })} </Show>
          {p.note}
        </span>
        <span class="edit-mend">
          <Button onClick={() => setAsks(false)}>{t("common.cancel")}</Button>
          <Button variant="danger" ref={(el: HTMLButtonElement) => queueMicrotask(() => el.focus())} onClick={() => void yes()}>
            {t("edit.remove")}
          </Button>
        </span>
        <Show when={error()}>
          <small class="error">{error()}</small>
        </Show>
      </div>
    </Show>
  );
}

