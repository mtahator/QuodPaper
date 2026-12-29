// The fields of *Home server* in *Connect a service*: the address, its port, the yes to the network,
// what was found, and how the other computer is set up. The words are read in home-server.ts.

import type { LlmPortSeen } from "@quodpaper/bindings";
import { Button, Icon, type MessageKey, t } from "@quodpaper/kit";
import { For, type JSX, Show, createSignal } from "solid-js";

import { copyText } from "../text/copy";
import { Field } from "./ConnectService";
import { PROGRAMS, type Wrong, modelName, splitPort, strongKey } from "./home-server";
import { Choice } from "./Settings";

export interface HomeFields {
  ports: string;
  /** The person trusts this network. */
  trusted: boolean;
  /** The address is in an overlay network, which asks for a yes of its own. */
  overlay: boolean;
  overlayYes: boolean;
  /** The port in the address, when the Port field names another one. */
  differ: string | null;
  wrong: Wrong | null;
  none: { why: "other" | "refused" | "silent"; ports: string } | null;
  several: LlmPortSeen[];
  /** The server that asked for a key. */
  needsKey: string;
  /** It answers everyone. */
  open: boolean;
}
export const emptyHome = (): HomeFields => ({ ports: "", trusted: false, overlay: false, overlayYes: false, differ: null, wrong: null, none: null, several: [], needsKey: "", open: false });

export function HomePlace(p: {
  address: string;
  onAddress: (a: string) => void;
  home: HomeFields;
  set: (h: Partial<HomeFields>) => void;
  settle: () => boolean;
  onPick: (at: LlmPortSeen) => void;
}): JSX.Element {
  const use = (port: string): void => {
    p.onAddress(splitPort(p.address).address);
    p.set({ ports: port, differ: null });
  };
  return (
    <>
      <div class="home-place">
        <Field label={t("connect.address")} note={t("home.address_note")}>
          <input class="ep-input" data-field="address" placeholder="192.168.1.20" spellcheck={false} value={p.address} onInput={(e) => (p.onAddress(e.currentTarget.value), p.set({ overlay: false, overlayYes: false, differ: null, none: null, several: [] }))} onChange={() => p.settle()} />
        </Field>
        <Field label={t("home.port")} note={p.home.wrong ? undefined : t("home.port_note")}>
          <input class="ep-input" data-field="port" inputmode="numeric" placeholder={t("home.port_hint")} spellcheck={false} aria-invalid={!!p.home.wrong} aria-describedby={p.home.wrong ? "home-port-wrong" : undefined} value={p.home.ports} onInput={(e) => p.set({ ports: e.currentTarget.value, wrong: null, differ: null, none: null, several: [] })} />
          <Show when={p.home.wrong}>
            {(w) => (
              <small class="error" id="home-port-wrong" role="alert">
                {t(`home.port.${w()}` as MessageKey)}
              </small>
            )}
          </Show>
        </Field>
      </div>
      <Show when={p.home.differ}>
        {(port) => (
          <div class="connect-note home-differ" role="alert">
            <span>{t("home.differ", { address: port(), field: p.home.ports })}</span>
            <Button onClick={() => use(port())}>{t("home.use_port", { port: port() })}</Button>
            <Button onClick={() => use(p.home.ports)}>{t("home.use_port", { port: p.home.ports })}</Button>
          </div>
        )}
      </Show>
      <label class="home-trust">
        <input type="checkbox" data-field="trust" checked={p.home.trusted} onChange={(e) => p.set({ trusted: e.currentTarget.checked })} />
        <span>{t("home.trust")}</span>
      </label>
      <Show when={p.home.overlay}>
        <label class="home-trust" role="alert">
          <input type="checkbox" data-field="overlay" checked={p.home.overlayYes} onChange={(e) => p.set({ overlayYes: e.currentTarget.checked })} />
          <span>{t("home.trust_overlay")}</span>
        </label>
      </Show>
      <Show when={p.home.none}>
        {(n) => (
          <div class="connect-trouble" role="alert">
            <Icon name="circle-alert" size={16} />
            <span>
              <strong>{t("home.none", { ports: n().ports })}</strong>
              <span>{t(`home.none.${n().why}` as MessageKey)}</span>
            </span>
          </div>
        )}
      </Show>
      <Show when={p.home.several.length > 0}>
        <div class="home-several" role="group" aria-label={t("home.several")}>
          <p>{t("home.several")}</p>
          <For each={p.home.several}>
            {(s) => (
              <button type="button" class="connect-service" data-port={s.port} onClick={() => p.onPick(s)}>
                <span class="connect-service-text">
                  <strong>
                    {s.program ?? t("connect.home")} · {t("home.at_port", { port: s.port })}
                  </strong>
                  <span class="muted">{s.state === "key" && (s.models ?? []).length === 0 ? t("home.asks_key") : (s.models ?? []).slice(0, 3).map(modelName).join(", ")}</span>
                </span>
                <Icon name="chevron-right" size={16} />
              </button>
            )}
          </For>
        </div>
      </Show>
    </>
  );
}

/** How each program lets other computers in, and where its key is set. */
export function HomeHelp(p: { onKey: (key: string) => void }): JSX.Element {
  const [program, setProgram] = createSignal<string>(PROGRAMS[0].id);
  const [made, setMade] = createSignal(false);
  const make = (): void => {
    const k = strongKey();
    p.onKey(k);
    copyText(k, t("home.made_key"));
    setMade(true);
  };
  return (
    <details class="connect-more home-help">
      <summary>{t("home.help")}</summary>
      <Choice label={t("home.help.program")} value={program()} options={PROGRAMS.map((x) => [x.id, x.name] as const)} onChange={setProgram} />
      <dl>
        <dt>{t("home.help.reach")}</dt>
        <dd>{t(`home.help.${program()}.open` as MessageKey)}</dd>
        <dt>{t("home.help.set_key")}</dt>
        <dd>{t(`home.help.${program()}.key` as MessageKey)}</dd>
      </dl>
      <Show when={program() === "llama" || program() === "vllm"}>
        <Button variant="quiet" onClick={make}>
          {t("home.make_key")}
        </Button>
        <Show when={made()}>
          <p class="muted" role="status">
            {t("home.made_key")}
          </p>
        </Show>
      </Show>
      <p class="muted">{t("home.help.safe")}</p>
    </details>
  );
}
