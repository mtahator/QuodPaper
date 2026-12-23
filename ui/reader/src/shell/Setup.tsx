// First-run setup (docs/design/first-run-setup.md): one subject per step, in the app's own theme.
// Shown once on the first start and again from the command palette. Every choice uses the same
// commands as Settings; downloads go on in the background after the setup closes.

import type { LlmServerKind } from "@quodpaper/bindings";
import { Button, Icon, type IconName, type MessageKey, THEMES, type Theme, setTheme, RunDot, t, theme, kept } from "@quodpaper/kit";
import { invoke } from "@tauri-apps/api/core";
import { For, type JSX, Match, Show, Switch, createSignal, onMount } from "solid-js";

import { addModelFolder, addServer, checkServerModel, chooseModels, languageModels, offerServerModels, removeServer, searchModels } from "../assistant/explain";
import { download, fetchModel, models, refreshModels, setDownload } from "../intel/state";
import { network, setNetwork } from "../references/state";
import { KINDS, routesFromRows } from "./where-models";
import { LocalWarning } from "./LocalWarning";

const DONE = kept("ep.setup-done", false, (v) => typeof v === "boolean");

/** Whether the setup ran (or was skipped) on this computer. */
export function setupDone(): boolean {
  // Where nothing can be kept, the setup is not forced on every start.
  return DONE.read(true);
}

function markDone(): void {
  DONE.write(true);
}

const STEPS = ["welcome", "look", "ai", "pages", "online", "ready"] as const;
type Step = (typeof STEPS)[number];
const STEP_ICON: Record<Step, IconName> = { welcome: "sparkles", look: "sun-moon", ai: "brain", pages: "scan-text", online: "globe", ready: "book-open" };

/** Colours of each theme's preview card (the theme tokens, ui/kit/src/tokens.css). */
const PREVIEW: Record<Theme, { bg: string; panel: string; fg: string; accent: string; page: string }> = {
  light: { bg: "#e9ebee", panel: "#f6f7f9", fg: "#1d2129", accent: "#2a64d6", page: "#ffffff" },
  sepia: { bg: "#ebe1cd", panel: "#f0e7d5", fg: "#3b3024", accent: "#85541c", page: "#f6ecd6" },
  dark: { bg: "#121417", panel: "#22252b", fg: "#e6e8ec", accent: "#7aa7f7", page: "#1f2126" },
  night: { bg: "#0e0b08", panel: "#1e1913", fg: "#ddd0b9", accent: "#d9a35a", page: "#1c1712" },
  contrast: { bg: "#000000", panel: "#000000", fg: "#ffffff", accent: "#ffd400", page: "#000000" },
};

type AiChoice = "found" | "service" | "local" | "later";
type Kind = LlmServerKind | "compatible";
const ADDRESS: Record<Kind, string> = { openai: "https://api.openai.com/v1", anthropic: "https://api.anthropic.com", ollama: "http://localhost:11434", compatible: "https://" };
const MODEL_HINT: Record<Kind, string> = { openai: "gpt-5", anthropic: "claude-sonnet-5-5", ollama: "qwen3:8b", compatible: "model name" };
const KIND_NAME: Record<Kind, string> = { openai: "OpenAI", anthropic: "Anthropic", ollama: "Ollama", compatible: "" };

/** How a model would run on this computer (hosts/reader/src-tauri/src/models.rs, `fit`). */
type Fit = "gpu" | "good" | "slow" | "no" | "unknown";
interface LlmChoice {
  id: string;
  name: string;
  note: string;
  size: number;
  licence: string;
  present: boolean;
  fit: Fit;
  best: boolean;
}
interface LlmOffer {
  ram: number | null;
  gpu: { device: string; total: number } | null;
  folder: string;
  models: LlmChoice[];
}
const CUSTOM = "custom";
const FIT_ICON: Record<Fit, IconName> = { gpu: "zap", good: "circle-check", slow: "clock", no: "circle-x", unknown: "circle-help" };

/** The file name of a link to a GGUF model, when it is one (the host checks it again). */
export function ggufName(url: string): string | null {
  const m = /^https:\/\/[^/?#]+\/[^?#]*?([A-Za-z0-9._-]+\.gguf)(?:[?#].*)?$/i.exec(url.trim());
  return m?.[1] ?? null;
}

/** One download the setup started, for the last step. */
interface Job {
  id: string;
  label: string;
  state: "waiting" | "running" | "done" | "failed";
  error?: string;
}
const [jobs, setJobs] = createSignal<Job[]>([]);
const setJob = (id: string, j: Partial<Job>): void => {
  setJobs((all) => all.map((x) => (x.id === id ? { ...x, ...j } : x)));
};

/** Run the downloads one after another (the status line shows one at a time). */
async function runJobs(list: { id: string; label: string; run: () => Promise<boolean> }[]): Promise<void> {
  setJobs(list.map((j) => ({ id: j.id, label: j.label, state: "waiting" as const })));
  for (const j of list) {
    setJob(j.id, { state: "running" });
    try {
      setJob(j.id, (await j.run()) ? { state: "done" } : { state: "failed", error: download()?.error ?? "" });
    } catch (e) {
      setJob(j.id, { state: "failed", error: String((e as Error).message ?? e) });
    }
  }
}

/** Download a language model (one offered, or from the user's link) and add its folder to the
 * model search. */
async function fetchLlm(id: string, total: number, call: () => Promise<string>): Promise<boolean> {
  setDownload({ id, received: 0, total });
  try {
    const folder = await call();
    setDownload(null);
    await addModelFolder(folder);
    await searchModels();
    return true;
  } catch (e) {
    setDownload({ id, received: 0, total, error: String(e) });
    return false;
  }
}

/** What the setup found out about this computer, in one line. */
function machine(o: LlmOffer | null): string {
  if (!o) return t("setup.ai.local_text");
  // As the memory is sold: 16 GB (Windows keeps a little of it, so 15.4 is counted up).
  const gib = (n: number): string => `${Math.max(1, Math.ceil(n / 2 ** 30 - 0.1))}\u00a0GB`;
  const ram = o.ram ? t("setup.ai.ram", { size: gib(o.ram) }) : "";
  const gpu = o.gpu ? t("setup.ai.gpu", { name: o.gpu.device, size: gib(o.gpu.total) }) : t("setup.ai.no_gpu");
  return [ram, gpu].filter(Boolean).join(" · ");
}

const size = (n: number): string => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1e6))} MB`);

export function QuodMark(props: { size: number }): JSX.Element {
  return (
    <svg class="quod-mark" width={props.size} height={props.size} viewBox="0 0 100 100" aria-hidden="true">
      <path
        fill="currentColor"
        d="M 55.035 77.531 A 35.300 35.300 0 1 1 77.531 55.035 A 16.000 16.000 0 0 0 67.534 51.500 A 24.700 24.700 0 1 0 51.500 67.534 A 16.000 16.000 0 0 0 55.035 77.531 Z"
      />
      <circle class="quod-mark-dot" cx="67.5" cy="67.5" r="10.6" />
    </svg>
  );
}

export function Setup(props: { onClose: () => void; onModelReady: () => void }): JSX.Element {
  const [step, setStep] = createSignal<Step>("welcome");
  const at = (): number => STEPS.indexOf(step());
  const [offer, setOffer] = createSignal<LlmOffer | null>(null);
  const found = (): string | null => languageModels()?.models.find((m) => m.kind === "chat")?.name ?? null;
  const [ai, setAi] = createSignal<AiChoice>("later");
  const [pick, setPick] = createSignal("");
  const [url, setUrl] = createSignal("");
  const chosen = (): LlmChoice | undefined => offer()?.models.find((m) => m.id === pick());
  const [kind, setKind] = createSignal<Kind>("openai");
  const [address, setAddress] = createSignal(ADDRESS.openai);
  const [key, setKey] = createSignal("");
  const [model, setModel] = createSignal("");
  const [connected, setConnected] = createSignal<string | null>(null);
  /** The system has no keyring: the key goes when the app closes. */
  const [keyForNow, setKeyForNow] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [layout, setLayout] = createSignal(true);
  const [latex, setLatex] = createSignal(false);
  const [online, setOnline] = createSignal(network().allowed);
  const page = (id: string) => models().find((m) => m.id === id);
  const groupSize = (id: string): number => models().filter((m) => m.group === id).reduce((a, m) => a + m.size, 0);

  onMount(() => {
    void refreshModels();
    void invoke<LlmOffer>("llm_offer")
      .then((o) => {
        setOffer(o);
        const here = o.models.find((m) => m.present);
        setPick(here?.id ?? o.models.find((m) => m.best)?.id ?? o.models[0]?.id ?? "");
        if (found()) setAi("found");
        else if (here) setAi("local");
      })
      .catch(() => setOffer(null));
  });

  const pickKind = (k: Kind): void => {
    setKind(k);
    setAddress(ADDRESS[k]);
    setConnected(null);
  };

  /** Connect the service: the server, its model, and every kind of work routed to it. */
  const connect = async (): Promise<boolean> => {
    setError(null);
    setBusy(true);
    try {
      const k = kind();
      const name = KIND_NAME[k] || address().replace(/^https?:\/\//, "").split("/")[0] || "Server";
      const server = await addServer({ kind: k === "compatible" ? "openai" : k, name, address: address().trim(), key: key().trim() || undefined });
      const m = model().trim();
      if (m) {
        await offerServerModels(server.id, [m]);
        // Next only when the model answered; the person corrects the address, key or name and tries again.
        const c = await checkServerModel(server.id, m);
        if (!c.ok) {
          await removeServer(server.id);
          setError(t("server.check_failed", { model: m, why: c.error ?? "" }));
          return false;
        }
        await chooseModels({ runs: "api", routes: routesFromRows(server.id, [{ model: m, kinds: [...KINDS] }], {}) });
      }
      setKeyForNow(server.key_until_closed ?? false);
      setConnected(name);
      return true;
    } catch (e) {
      setError(String((e as Error).message ?? e));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const canNext = (): boolean => {
    if (step() !== "ai") return true;
    if (ai() === "service") return address().trim().length > 8 && model().trim().length > 0 && !busy();
    if (ai() === "local") return pick() === CUSTOM ? ggufName(url()) !== null : !!chosen();
    return true;
  };

  const next = async (): Promise<void> => {
    if (step() === "ai" && ai() === "service" && !connected() && !(await connect())) return;
    if (step() === "online" && online() !== network().allowed) await setNetwork({ allowed: online() }).catch(() => undefined);
    if (step() === "online") start();
    setStep(STEPS[Math.min(at() + 1, STEPS.length - 1)] ?? "ready");
  };

  /** Start the chosen downloads (once, on reaching the last step). */
  let started = false;
  const start = (): void => {
    if (started) return;
    started = true;
    const list: { id: string; label: string; run: () => Promise<boolean> }[] = [];
    if (layout() && !page("egret-medium")?.present) list.push({ id: "egret-medium", label: t("setup.pages.layout"), run: () => fetchModel("egret-medium") });
    if (latex() && !page("latex-ocr")?.present) list.push({ id: "latex-ocr", label: t("setup.pages.latex"), run: () => fetchModel("latex-ocr") });
    const o = offer();
    const c = chosen();
    const link = url().trim();
    if (ai() === "local" && pick() === CUSTOM) {
      list.push({ id: CUSTOM, label: ggufName(link) ?? link, run: () => fetchLlm(CUSTOM, 0, () => invoke<string>("fetch_llm_url", { url: link })) });
    } else if (ai() === "local" && c && !c.present) {
      list.push({ id: c.id, label: c.name, run: () => fetchLlm(c.id, c.size, () => invoke<string>("fetch_llm", { id: c.id })) });
    } else if (ai() === "local" && o) void addModelFolder(o.folder).then(searchModels);
    void runJobs(list).then(() => props.onModelReady());
  };

  const close = (): void => {
    markDone();
    props.onClose();
  };

  const aiSummary = (): string => {
    if (ai() === "service" && connected()) return [t("setup.ready.ai_service", { name: connected() ?? "" }), keyForNow() ? t("setup.ready.key_for_now") : ""].filter(Boolean).join(". ");
    if (ai() === "local") return t("setup.ready.ai_local", { name: pick() === CUSTOM ? (ggufName(url()) ?? "") : (chosen()?.name ?? "") });
    if (ai() === "found") return t("setup.ready.ai_local", { name: found() ?? "" });
    return t("setup.ready.ai_none");
  };

  return (
    <div class="setup-scrim">
      <div class="setup" role="dialog" aria-modal="true" aria-label={t("setup.title")}>
        <nav class="setup-rail" aria-label={t("setup.title")}>
          <div class="setup-brand">
            <QuodMark size={28} />
            <strong>QuodPaper</strong>
          </div>
          <ol class="setup-steps">
            <For each={STEPS}>
              {(s, i) => (
                <li class="setup-step" data-state={i() < at() ? "done" : i() === at() ? "now" : "next"} aria-current={i() === at() ? "step" : undefined}>
                  <span class="setup-step-dot">
                    <Icon name={i() < at() ? "check" : STEP_ICON[s]} size={14} />
                  </span>
                  <span>{t(`setup.step.${s}` as MessageKey)}</span>
                </li>
              )}
            </For>
          </ol>
          <Show when={step() !== "ready"}>
            <button type="button" class="setup-skip" onClick={close}>
              {t("setup.skip")}
            </button>
          </Show>
        </nav>

        <div class="setup-main">
          <div class="setup-body" data-step={step()}>
            <Switch>
              <Match when={step() === "welcome"}>
                <div class="setup-hero">
                  <QuodMark size={72} />
                  <h1>{t("setup.welcome.title")}</h1>
                  <p class="setup-lead">{t("setup.welcome.lead")}</p>
                </div>
                <div class="setup-features">
                  <Feature icon="quote" title={t("setup.welcome.cited")} text={t("setup.welcome.cited_text")} />
                  <Feature icon="sparkles" title={t("setup.welcome.explain")} text={t("setup.welcome.explain_text")} />
                  <Feature icon="network" title={t("setup.welcome.discover")} text={t("setup.welcome.discover_text")} />
                </div>
              </Match>

              <Match when={step() === "look"}>
                <h1>{t("setup.look.title")}</h1>
                <p class="setup-lead">{t("setup.look.lead")}</p>
                <div class="setup-themes" role="radiogroup" aria-label={t("setup.look.title")}>
                  <For each={THEMES.filter((th) => th !== "contrast")}>
                    {(th) => {
                      const c = PREVIEW[th];
                      return (
                        <button type="button" role="radio" class="setup-theme" aria-checked={theme() === th} onClick={() => setTheme(th)}>
                          <span class="setup-theme-preview" style={{ background: c.bg, color: c.fg }}>
                            <span class="setup-theme-bar" style={{ background: c.panel }} />
                            <span class="setup-theme-page" style={{ background: c.page }}>
                              <span style={{ background: c.fg }} />
                              <span style={{ background: c.fg }} />
                              <span style={{ background: c.accent }} />
                              <span style={{ background: c.fg }} />
                            </span>
                          </span>
                          <span class="setup-theme-name">
                            <Show when={theme() === th}>
                              <Icon name="circle-check" size={14} />
                            </Show>
                            {t(`theme.${th}`)}
                          </span>
                        </button>
                      );
                    }}
                  </For>
                </div>
              </Match>

              <Match when={step() === "ai"}>
                <h1>{t("setup.ai.title")}</h1>
                <p class="setup-lead">{t("setup.ai.lead")}</p>
                <div class="setup-options" role="radiogroup" aria-label={t("setup.ai.title")}>
                  <Show when={found()}>
                    <Option on={ai() === "found"} icon="cpu" title={t("setup.ai.found")} text={t("setup.ai.found_text", { name: found() ?? "" })} pick={() => setAi("found")}>
                      <div class="setup-form">
                        <LocalWarning />
                      </div>
                    </Option>
                  </Show>
                  <Option on={ai() === "service"} icon="cloud" title={t("setup.ai.service")} text={t("setup.ai.service_text")} pick={() => setAi("service")}>
                    <div class="setup-form">
                      <div class="setup-kinds" role="radiogroup" aria-label={t("setup.ai.kind")}>
                        <For each={["openai", "anthropic", "ollama", "compatible"] as Kind[]}>
                          {(k) => (
                            <button type="button" role="radio" class="setup-chip" aria-checked={kind() === k} onClick={() => pickKind(k)}>
                              {KIND_NAME[k] || t("setup.ai.compatible")}
                            </button>
                          )}
                        </For>
                      </div>
                      <label class="setup-field">
                        <span>{t("setup.ai.address")}</span>
                        <input class="ep-input" value={address()} onInput={(e) => setAddress(e.currentTarget.value)} />
                      </label>
                      <Show when={kind() !== "ollama"}>
                        <label class="setup-field">
                          <span>{t("setup.ai.key")}</span>
                          <input class="ep-input" type="password" autocomplete="off" value={key()} onInput={(e) => setKey(e.currentTarget.value)} />
                          <small class="muted">{t("setup.ai.key_note")}</small>
                        </label>
                      </Show>
                      <label class="setup-field">
                        <span>{t("setup.ai.model")}</span>
                        <input class="ep-input" placeholder={MODEL_HINT[kind()]} value={model()} onInput={(e) => setModel(e.currentTarget.value)} />
                      </label>
                      <Show when={connected() || busy()}>
                        <p class="setup-ok" role="status">
                          <RunDot state={connected() ? "ok" : "loading"} /> {connected() ? t("setup.ai.connected", { name: connected() ?? "" }) : t("server.light.loading")}
                        </p>
                      </Show>
                    </div>
                  </Option>
                  <Option on={ai() === "local"} icon="file-down" title={t("setup.ai.local")} text={machine(offer())} pick={() => setAi("local")}>
                    <div class="setup-form">
                      <LocalWarning />
                      <Show when={offer()} fallback={<p class="muted">{t("setup.ai.checking")}</p>}>
                        {(o) => (
                          <div class="setup-llms" role="radiogroup" aria-label={t("setup.ai.local")}>
                            <For each={o().models}>
                              {(m) => (
                                <button type="button" role="radio" class="setup-llm" aria-checked={pick() === m.id} data-fit={m.fit} onClick={() => setPick(m.id)}>
                                  <span class="setup-llm-name">
                                    <strong>{m.name}</strong>
                                    <span class="muted">{m.present ? t("setup.ai.here") : `${size(m.size)} · ${m.licence}`}</span>
                                  </span>
                                  <span class="muted setup-llm-note">
                                    <Show when={m.best}>
                                      <span class="setup-best">{t("setup.ai.best")}</span>
                                    </Show>
                                    {m.note}
                                  </span>
                                  <span class="setup-fit">
                                    <Icon name={FIT_ICON[m.fit]} size={13} />
                                    {t(`setup.fit.${m.fit}` as MessageKey)}
                                  </span>
                                </button>
                              )}
                            </For>
                            <button type="button" role="radio" class="setup-llm" aria-checked={pick() === CUSTOM} data-fit="unknown" onClick={() => setPick(CUSTOM)}>
                              <span class="setup-llm-name">
                                <strong>{t("setup.ai.own")}</strong>
                              </span>
                              <span class="muted setup-llm-note">{t("setup.ai.own_text")}</span>
                            </button>
                            <Show when={pick() === CUSTOM}>
                              <label class="setup-field">
                                <span>{t("setup.ai.link")}</span>
                                <input class="ep-input" placeholder="https://huggingface.co/…/resolve/main/model-Q4_K_M.gguf" value={url()} onInput={(e) => setUrl(e.currentTarget.value)} />
                                <small class="muted">{t("setup.ai.link_note")}</small>
                              </label>
                            </Show>
                          </div>
                        )}
                      </Show>
                    </div>
                  </Option>
                  <Option on={ai() === "later"} icon="circle-help" title={t("setup.ai.later")} text={t("setup.ai.later_text")} pick={() => setAi("later")} />
                </div>
                <Show when={error()}>
                  <p class="error">{error()}</p>
                </Show>
              </Match>

              <Match when={step() === "pages"}>
                <h1>{t("setup.pages.title")}</h1>
                <p class="setup-lead">{t("setup.pages.lead")}</p>
                <div class="setup-options">
                  <Check on={layout()} present={!!page("egret-medium")?.present} icon="image" title={t("setup.pages.layout")} text={t("setup.pages.layout_text", { size: size(groupSize("egret-medium")) })} set={setLayout} />
                  <Check on={latex()} present={!!page("latex-ocr")?.present} icon="sigma" title={t("setup.pages.latex")} text={t("setup.pages.latex_text", { size: size(groupSize("latex-ocr")) })} set={setLatex} />
                </div>
                <p class="setup-note">
                  <Icon name="circle-check" size={14} /> {t("setup.pages.ocr")}
                </p>
              </Match>

              <Match when={step() === "online"}>
                <h1>{t("setup.online.title")}</h1>
                <p class="setup-lead">{t("setup.online.lead")}</p>
                <div class="setup-options">
                  <Check on={online()} present={false} icon="globe" title={t("setup.online.allow")} text={t("setup.online.allow_text")} set={setOnline} />
                </div>
              </Match>

              <Match when={step() === "ready"}>
                <div class="setup-hero">
                  <span class="setup-done-badge">
                    <Icon name="check" size={28} />
                  </span>
                  <h1>{t("setup.ready.title")}</h1>
                  <p class="setup-lead">{t("setup.ready.lead")}</p>
                </div>
                <ul class="setup-summary">
                  <li>
                    <Icon name="sun-moon" size={16} /> {t("setup.ready.theme", { name: t(`theme.${theme()}`) })}
                  </li>
                  <li>
                    <Icon name="brain" size={16} /> {aiSummary()}
                  </li>
                  <li>
                    <Icon name="globe" size={16} /> {online() ? t("setup.ready.online_on") : t("setup.ready.online_off")}
                  </li>
                </ul>
                <Show when={jobs().length > 0} fallback={<p class="muted">{t("setup.ready.nothing")}</p>}>
                  <ul class="setup-jobs">
                    <For each={jobs()}>
                      {(j) => {
                        const pct = (): number => {
                          const d = download();
                          return j.state === "done" ? 100 : d && d.id === j.id && d.total ? Math.round((100 * d.received) / d.total) : 0;
                        };
                        return (
                          <li class="setup-job" data-state={j.state}>
                            <div class="setup-job-head">
                              <span>{j.label}</span>
                              <span class="muted">
                                {j.state === "waiting" ? t("setup.ready.waiting") : j.state === "done" ? t("setup.ready.done") : j.state === "failed" ? t("setup.ready.failed", { error: j.error ?? "" }) : `${pct()} %`}
                              </span>
                            </div>
                            <div class="setup-bar">
                              <span style={{ "inline-size": `${pct()}%` }} />
                            </div>
                          </li>
                        );
                      }}
                    </For>
                  </ul>
                </Show>
              </Match>
            </Switch>
          </div>

          <div class="setup-actions">
            <Show when={at() > 0 && step() !== "ready"}>
              <Button icon="arrow-left" onClick={() => setStep(STEPS[at() - 1] ?? "welcome")}>
                {t("setup.back")}
              </Button>
            </Show>
            <span class="setup-count muted">
              {at() + 1} / {STEPS.length}
            </span>
            <Show
              when={step() === "ready"}
              fallback={
                <Button variant="primary" disabled={!canNext()} onClick={() => void next()}>
                  {busy() ? t("setup.ai.connecting") : t("setup.next")}
                </Button>
              }
            >
              <Button variant="primary" onClick={close}>
                {t("setup.finish")}
              </Button>
            </Show>
          </div>
        </div>
      </div>
    </div>
  );
}

function Feature(p: { icon: IconName; title: string; text: string }): JSX.Element {
  return (
    <div class="setup-feature">
      <span class="setup-icon">
        <Icon name={p.icon} size={18} />
      </span>
      <strong>{p.title}</strong>
      <span class="muted">{p.text}</span>
    </div>
  );
}

function Option(p: { on: boolean; icon: IconName; title: string; text: string; pick: () => void; children?: JSX.Element }): JSX.Element {
  return (
    <div class="setup-option" data-on={p.on}>
      <button type="button" role="radio" aria-checked={p.on} class="setup-option-head" onClick={p.pick}>
        <span class="setup-icon">
          <Icon name={p.icon} size={18} />
        </span>
        <span class="setup-option-text">
          <strong>{p.title}</strong>
          <span class="muted">{p.text}</span>
        </span>
        <span class="setup-radio" />
      </button>
      <Show when={p.on && p.children}>{p.children}</Show>
    </div>
  );
}

function Check(p: { on: boolean; present: boolean; icon: IconName; title: string; text: string; set: (v: boolean) => void }): JSX.Element {
  return (
    <label class="setup-option setup-check" data-on={p.on || p.present}>
      <span class="setup-option-head">
        <span class="setup-icon">
          <Icon name={p.icon} size={18} />
        </span>
        <span class="setup-option-text">
          <strong>{p.title}</strong>
          <span class="muted">{p.present ? t("setup.pages.here") : p.text}</span>
        </span>
        <input type="checkbox" class="setup-switch" checked={p.on || p.present} disabled={p.present} onChange={(e) => p.set(e.currentTarget.checked)} />
      </span>
    </label>
  );
}
