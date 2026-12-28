// Settings → AI model, folded away: where models run (this computer, everything on one service, or
// each kind of work by itself), the limit for a paper, the air-gap switch, and the servers the
// person adds (keys in the system's key store) with the models each is to use.

import type { LlmModels, LlmRuns, LlmServer, LlmServerKind } from "@quodpaper/bindings";
import { Button, Icon, IconButton, type MessageKey, RunDot, type RunState, showToast, t } from "@quodpaper/kit";
import { For, type JSX, Show, createMemo, createSignal } from "solid-js";

import { addServer, checkServerModel, checking, chooseModels, modelsOfServer, offerServerModels, removeServer } from "../assistant/explain";
import { EnhancingSwitch } from "../connections/Enhancing";
import { network, setNetwork } from "../references/state";
import { EXAMPLE_ADDRESS } from "./connect";
import { modelName } from "./home-server";
import { ChangeServer } from "./HomeServer";
import { Choice } from "./Settings";
import { custom, doneHere, EQUATIONS, equationModel, everything, LIMITS, lightOf, mainModel, type Mode, type ModelRow, modeOf, routeOf, ROUTED, routesFromRows, rowModels, serverModels, tickKind, type Work } from "./where-models";
import { EquationModel, PaperLimit, SendsPictures, underWork, WorkRows } from "./Work";

const MODES: Mode[] = ["local", "everything", "custom"];
const SERVER_KINDS: LlmServerKind[] = ["openai", "anthropic", "ollama"];

export function WhereModelsRun(p: { all: LlmModels | null; run: (f: () => Promise<unknown>) => Promise<void>; busy: boolean }): JSX.Element {
  const runs = (): LlmRuns => p.all?.runs ?? "local";
  const servers = (): LlmServer[] => p.all?.servers ?? [];
  const routes = (): Record<string, string> => (p.all?.routes ?? {}) as Record<string, string>;
  const offered = (): [string, string][] => serverModels(servers());
  const mode = (): Mode => modeOf(p.all);
  const choose = (i: Parameters<typeof chooseModels>[0]): void => void p.run(() => chooseModels(i));
  const pick = (m: Mode): void => {
    if (m === "local") choose({ runs: "local" });
    else if (m === "everything") choose(everything(mainModel(p.all)));
    // From *This computer*, what was chosen before comes back.
    else if (p.all) choose(custom(runs() === "local" ? { ...p.all, runs: "hybrid" } : p.all));
  };
  const to = (kind: Work): string | null => {
    const r = routeOf(kind, runs(), routes(), servers());
    return r === "local" ? null : r;
  };
  return (
    <div class="runs-card">
      <h4>{t("runs.title")}</h4>
      <div class="runs-choice" role="radiogroup" aria-label={t("runs.title")}>
        <For each={MODES}>
          {(m) => (
            <label class="runs-option" classList={{ chosen: mode() === m }}>
              <input type="radio" name="runs" value={m} checked={mode() === m} disabled={p.busy || (m !== "local" && offered().length === 0)} onChange={() => pick(m)} />
              <span>
                <strong>{t(`runs.mode.${m}`)}</strong>
                <span class="muted">{t(`runs.mode.${m}_note`)}</span>
              </span>
            </label>
          )}
        </For>
      </div>
      <Show when={offered().length === 0}>
        <p class="muted">{t("runs.no_server")}</p>
      </Show>
      <Show when={mode() === "everything"}>
        <Show when={offered().length > 1}>
          <Choice label={t("runs.model")} value={mainModel(p.all)} options={offered()} onChange={(m) => choose(everything(m))} />
        </Show>
        <SendsPictures />
        <EquationModel />
        <EnhancingSwitch />
      </Show>
      <Show when={mode() === "custom"}>
        <WorkRows
          to={to}
          models={offered()}
          disabled={p.busy}
          off={(kind) => t(doneHere(kind, p.all) ? "runs.here" : kind === EQUATIONS && equationModel(p.all)?.offered ? "runs.not_chosen" : "runs.off")}
          onSwitch={(kind, on) => choose(custom(p.all, { [kind]: on ? mainModel(p.all) : "local" }))}
          onModel={(kind, m) => choose(custom(p.all, { [kind]: m }))}
          under={(kind) => (
            <>
              {underWork(kind)}
              <Show when={kind === EQUATIONS}>
                <EnhancingSwitch />
              </Show>
            </>
          )}
        />
      </Show>
      <Show when={mode() !== "local"}>
        <PaperLimit limit={p.all?.paper_limit ?? LIMITS.normal} own={mode() === "custom"} onChange={(n) => choose({ paper_limit: n })} />
        <p class="muted">{t("runs.kept_here")}</p>
      </Show>
      <label class="settings-row">
        <span>
          {t("runs.air_gap")}
          <span class="muted small block">{t("runs.air_gap_note")}</span>
        </span>
        <input type="checkbox" checked={network().air_gapped} onChange={(e) => void p.run(() => setNetwork({ air_gapped: e.currentTarget.checked }))} />
      </label>
      <AddServer runs={runs()} routes={routes()} run={p.run} busy={p.busy} />
    </div>
  );
}

/** The services that are connected, each model with its light. */
export function ServerList(p: { servers: LlmServer[]; run: (f: () => Promise<unknown>) => Promise<void>; busy: boolean }): JSX.Element {
  return (
    <div class="servers">
      <h3>{t("server.title")}</h3>
      <ul class="model-list">
        {/* By id: the list is read again after every change, and what is typed in a row stays. */}
        <For each={p.servers.map((s) => s.id)}>
          {(id) => {
            const server = createMemo<LlmServer>((old) => p.servers.find((s) => s.id === id) ?? old, p.servers.find((s) => s.id === id)!);
            return <ServerRow server={server()} run={p.run} busy={p.busy} />;
          }}
        </For>
      </ul>
    </div>
  );
}

/** A server by hand: its own name, and several models at once, each with its work. */
function AddServer(p: { runs: LlmRuns; routes: Record<string, string>; run: (f: () => Promise<unknown>) => Promise<void>; busy: boolean }): JSX.Element {
  const [kind, setKind] = createSignal<LlmServerKind>("openai");
  const [name, setName] = createSignal("");
  const [address, setAddress] = createSignal("");
  const [key, setKey] = createSignal("");
  const [trusted, setTrusted] = createSignal(false);
  /** Plain http to another computer needs the yes of *Home server*; which place it is, the engine says. */
  const plain = (): boolean => /^http:\/\/(?!localhost[:/]|localhost$)/i.test(address().trim());
  const empty = (): ModelRow => ({ model: "", kinds: [] });
  const [rows, setRows] = createSignal<ModelRow[]>([empty()]);
  const setModel = (at: number, model: string): void => {
    setRows(rows().map((r, i) => (i === at ? { ...r, model } : r)));
  };
  const add = (): void =>
    void p.run(async () => {
      const server = await addServer({ kind: kind(), name: name().trim() || address().trim(), address: address(), key: key() || undefined, trusted: plain() && trusted() });
      const models = rowModels(rows());
      if (models.length > 0) {
        await offerServerModels(server.id, models);
        const checks = await Promise.all(models.map((m) => checkServerModel(server.id, m)));
        const good = rows().filter((r) => checks[models.indexOf(r.model.trim())]?.ok);
        // Work goes only to a model that answered; it needs a switch that lets it leave this computer.
        if (good.length > 0) await chooseModels({ runs: p.runs === "local" ? "hybrid" : p.runs, routes: routesFromRows(server.id, good, p.routes) });
      }
      setName("");
      setAddress("");
      setKey("");
      setTrusted(false);
      setRows([empty()]);
    });
  return (
    <details class="server-add">
      <summary>{t("server.by_hand")}</summary>
      <div class="server-add-form">
        <Choice label={t("server.kind")} value={kind()} options={SERVER_KINDS.map((k) => [k, t(`server.kind.${k}` as MessageKey)] as const)} onChange={(k) => setKind(k as LlmServerKind)} />
        <label class="settings-row">
          <span>{t("server.name")}</span>
          <input class="ep-input" value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        </label>
        <label class="settings-row">
          <span>{t("server.address")}</span>
          <input class="ep-input" placeholder={kind() === "ollama" ? "http://localhost:11434" : EXAMPLE_ADDRESS} value={address()} onInput={(e) => setAddress(e.currentTarget.value)} />
        </label>
        <Show when={plain()}>
          <label class="home-trust">
            <input type="checkbox" checked={trusted()} onChange={(e) => setTrusted(e.currentTarget.checked)} />
            <span>{t("home.trust")}</span>
          </label>
        </Show>
        <Show when={kind() !== "ollama"}>
          <label class="settings-row">
            <span>{t("server.key")}</span>
            <input class="ep-input" type="password" autocomplete="off" value={key()} onInput={(e) => setKey(e.currentTarget.value)} />
          </label>
        </Show>
        <div class="server-model-rows">
          <span class="settings-label">{t("server.models")}</span>
          <span class="muted small">{t("server.models_note")}</span>
          <For each={rows()}>
            {(r, i) => (
              <div class="server-model-row">
                <div class="row">
                  <input
                    class="ep-input"
                    aria-label={t("server.model")}
                    placeholder={kind() === "anthropic" ? "claude-opus-5-5" : kind() === "ollama" ? "qwen3:8b" : "anthropic/claude-opus-5.5"}
                    value={r.model}
                    onInput={(e) => setModel(i(), e.currentTarget.value)}
                  />
                  <Show when={rows().length > 1}>
                    <IconButton icon="x" size="sm" label={t("server.remove_model")} onClick={() => setRows(rows().filter((_, j) => j !== i()))} />
                  </Show>
                </div>
                <div class="server-model-kinds" role="group" aria-label={t("server.model_work")}>
                  <For each={ROUTED}>
                    {(k) => (
                      <label class="chip-check">
                        <input type="checkbox" checked={r.kinds.includes(k)} onChange={(e) => setRows(tickKind(rows(), i(), k, e.currentTarget.checked))} />
                        {t(`runs.kind.${k}` as MessageKey)}
                      </label>
                    )}
                  </For>
                </div>
              </div>
            )}
          </For>
          <Button variant="quiet" icon="plus" onClick={() => setRows([...rows(), empty()])}>
            {t("server.another_model")}
          </Button>
        </div>
        <Button icon="plus" disabled={p.busy || !address().trim()} onClick={add}>
          {t("server.add")}
        </Button>
      </div>
    </details>
  );
}

/** A model of a server with its light: as the dot of the chat's model button: blinking while it is checked, green when it answered, red with why when not. */
function ServerModel(p: { server: LlmServer; model: string }): JSX.Element {
  const light = (): RunState => lightOf(p.server, p.model, checking());
  return (
    <li>
      <RunDot state={light()} />
      <span class="server-model-name" title={p.model}>{modelName(p.model)}</span>
      <span class="muted" role="status">
        {t(`server.light.${light()}` as MessageKey)}
      </span>
      <Show when={light() !== "loading"}>
        <Button variant="quiet" aria-label={`${t(light() === "off" ? "server.check" : "server.check_again")}: ${p.model}`} onClick={() => void checkServerModel(p.server.id, p.model).catch((e: unknown) => showToast(String((e as Error).message ?? e)))}>
          {t(light() === "off" ? "server.check" : "server.check_again")}
        </Button>
      </Show>
      <Show when={light() === "failed"}>
        <span class="error server-model-why">{p.server.checks?.[p.model]?.error ?? ""}</span>
      </Show>
    </li>
  );
}

function ServerRow(p: { server: LlmServer; run: (f: () => Promise<unknown>) => Promise<void>; busy: boolean }): JSX.Element {
  const s = (): LlmServer => p.server;
  const [found, setFound] = createSignal<string[] | null>(null);
  const [ticked, setTicked] = createSignal<Set<string>>(new Set());
  const [asking, setAsking] = createSignal(false);
  const test = (): void =>
    void p.run(async () => {
      setAsking(true);
      try {
        const list = await modelsOfServer(s().id);
        setFound(list);
        setTicked(new Set((s().models ?? []).filter((m) => list.includes(m))));
      } finally {
        setAsking(false);
      }
    });
  const tick = (m: string, on: boolean): void => {
    const next = new Set(ticked());
    if (on) next.add(m);
    else next.delete(m);
    setTicked(next);
  };
  const facts = (): string => [s().address, s().on_this_computer ? t("server.here") : s().at_home ? t(s().address.startsWith("https:") ? "server.at_home_safe" : "server.at_home") : "", s().key_until_closed ? t("server.key_until_closed") : s().has_key ? t("server.has_key") : t("server.no_key")].filter(Boolean).join(" · ");
  return (
    <li class="model-row server-row">
      <Icon name={s().on_this_computer ? "laptop" : s().at_home ? "house" : "cloud"} size={16} />
      <div class="model-text">
        <strong>{s().name}</strong>
        <span class="muted">{facts()}</span>
        <ul class="server-lights">
          <For each={s().models ?? []}>{(m) => <ServerModel server={s()} model={m} />}</For>
        </ul>
        <Show when={asking()}>
          <span class="muted" role="status">
            {t("server.testing")}
          </span>
        </Show>
        <Show when={found()}>
          {(list) => (
            <Show when={list().length > 0} fallback={<span class="muted">{t("server.found_none")}</span>}>
              <span class="muted">{t("server.found", { n: list().length })}</span>
              <div class="server-models">
                <For each={list()}>
                  {(m) => (
                    <label>
                      <input type="checkbox" checked={ticked().has(m)} onChange={(e) => tick(m, e.currentTarget.checked)} /> <span title={m}>{modelName(m)}</span>
                    </label>
                  )}
                </For>
              </div>
              <Button disabled={p.busy} onClick={() => void p.run(async () => {
                const models = list().filter((m) => ticked().has(m));
                await offerServerModels(s().id, models);
                setFound(null);
                await Promise.all(models.filter((m) => !s().checks?.[m]?.ok).map((m) => checkServerModel(s().id, m)));
              })}>
                {t("server.offer")}
              </Button>
            </Show>
          )}
        </Show>
        <ChangeServer server={s()} />
      </div>
      <div class="row">
        <Button variant="quiet" aria-label={`${t("server.test")}: ${s().name}`} disabled={p.busy} onClick={test}>
          {t("server.test")}
        </Button>
        <IconButton icon="x" size="sm" label={t("server.remove", { server: s().name })} disabled={p.busy} onClick={() => void p.run(() => removeServer(s().id))} />
      </div>
    </li>
  );
}
