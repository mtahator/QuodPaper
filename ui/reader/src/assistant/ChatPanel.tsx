// Chat: chatting with one paper, several or the whole library (P1.M6.UI.1–3, design
// §17.14, §17.18). Answers are formatted Markdown; every [n] is a chip — to the passage it stands
// on, or, in the web colour, to the web page it comes from.

import type { ChatTurn, Cite, Paper, PaperScope, WebSource } from "@quodpaper/bindings";
import { Button, Dialog, Icon, IconButton, RunDot, type RunState, dismissable, openMenu, openedMenu, sendKey, sends, t, primary } from "@quodpaper/kit";
import { For, type JSX, Show, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";

import { openExternal } from "../host";
import { openSettings } from "../shell/settings-page";
import { quoteToNotes } from "../notes/state";
import { network, setNetwork } from "../references/state";
import { RichText } from "../text/RichText";
import {
  ask,
  asking,
  chat,
  chatModel,
  chats,
  chooseScope,
  failure,
  loadChats,
  mode,
  newChat,
  noneTicked,
  openChat,
  pickModel,
  removeChat,
  renameChat,
  scope,
  setMode,
  setWeb,
  stopAnswer,
  web,
} from "./chat";
import { aiMissing, checking, followRuntime, languageModels, refreshLanguageModels, runtimeStatus } from "./explain";
import { chatChoices } from "../shell/model-choice";
import { Fault, runHere, sayState, sayWhy, shortName, Tile } from "../shell/ModelState";
import { modelName } from "../shell/home-server";
import { faulty, type Offered, placeOf, standingOf } from "../shell/where-models";
import { NoModel } from "../shell/NoModel";
import { chipsByPage } from "../shell/chips";
import { PlaceChip } from "../shell/PlaceChip";
import { copyText } from "../text/copy";

export interface ChatPanelProps {
  paper: Paper;
  openPapers: Paper[];
  /** Open the cited paper at the passage and mark it. */
  onCite: (cite: Cite) => void;
}

/** The ways to answer (design §17.19), as the composer offers them. */
const WAYS = [
  { mode: "facts", icon: "quote", label: "chat.mode_facts", tip: "chat.mode_facts_tip" },
  { mode: "understanding", icon: "brain", label: "chat.mode_understanding", tip: "chat.mode_understanding_tip" },
  { mode: "quick_read", icon: "zap", label: "chat.mode_quick", tip: "chat.mode_quick_tip" },
] as const;
const way = (): (typeof WAYS)[number] => WAYS.find((w) => w.mode === mode()) ?? WAYS[0];
const pickWay = (at: DOMRect): void =>
  openMenu(t("chat.mode"), WAYS.map((w) => ({ label: t(w.label), icon: w.icon, tip: t(w.tip), choice: true, checked: mode() === w.mode, run: () => setMode(w.mode) })), at, "above");

/** The answer as Markdown without its cites (to copy or keep in notes). */
function plain(answer: string): string {
  return answer
    .replace(/ ?\[(\d+(?:\s*[,–-]\s*\d+)*)\]/g, "")
    .replace(/[ \t]+([.,;:])/g, "$1")
    .trim();
}

/** Lines the composer grows to before it scrolls. */
const MOST_LINES = 8;

export function ChatPanel(props: ChatPanelProps): JSX.Element {
  const [question, setQuestion] = createSignal("");
  const [listOpen, setListOpen] = createSignal(false);
  const [aboutOpen, setAboutOpen] = createSignal(false);
  const [removing, setRemoving] = createSignal<{ id: string; title: string } | null>(null);
  const [renaming, setRenaming] = createSignal<{ id: string; title: string } | null>(null);
  let input: HTMLTextAreaElement | undefined;
  let end: HTMLDivElement | undefined;

  onMount(() => {
    if (!languageModels()) void refreshLanguageModels();
  });

  // A new paper in view: a new chat about it, unless the chat in view is about it.
  createEffect(
    on(
      () => props.paper.id,
      (id) => {
        const c = chat();
        if (!c || !(c.scope.papers ?? []).includes(id)) {
          newChat();
          chooseScope({ papers: [id] });
        }
        void loadChats(id);
      },
    ),
  );
  createEffect(
    on(
      () => [chat()?.turns.length, asking()?.text],
      () => end?.scrollIntoView({ block: "end" }),
    ),
  );

  /** The composer grows with its text, up to `MOST_LINES`, then scrolls. */
  const fit = (): void => {
    if (!input) return;
    input.style.height = "auto";
    const line = Number.parseFloat(getComputedStyle(input).lineHeight) || 20;
    input.style.height = `${Math.min(input.scrollHeight, Math.ceil(line * MOST_LINES))}px`;
  };
  createEffect(on(question, () => queueMicrotask(fit)));

  const several = (): boolean => (scope()?.papers?.length ?? 2) > 1;
  const scopeLabel = (): string => {
    const s = scope();
    if (!s || (!s.papers && !s.collection)) return t("chat.library");
    const n = s.papers?.length ?? 0;
    return n === 1 ? t("chat.this_paper") : t("chat.papers", { n });
  };
  const titleOf = (paper: string): string => {
    const p = props.openPapers.find((x) => x.id === paper) ?? (props.paper.id === paper ? props.paper : undefined);
    const name = p?.title ?? p?.original_name ?? "";
    return name.length > 24 ? `${name.slice(0, 22)}…` : name;
  };
  const chipLabel = (c: Cite): string => (several() && titleOf(c.paper) ? `${titleOf(c.paper)}, ${t("explain.page_chip", { n: c.page })}` : t("explain.page_chip", { n: c.page }));
  /** The model that answers the chat in view. */
  const model = (): Offered | null => chatModel().model;
  const state = () => (model() ? standingOf(model()!, checking()) : null);

  // Where the model runs (design §17.19): a dot by the model button.
  onMount(followRuntime);
  /** The dot of the model on this computer is its own only while it is the one that is loaded. */
  const hereNow = (): boolean => model()?.local?.id === runtimeStatus()?.model;
  const where = (): RunState => {
    const m = model();
    if (!m) return "off";
    if (m.server) return state()?.run ?? "off";
    return m.local?.problem ? "failed" : hereNow() ? runHere() : "off";
  };
  const whereText = (): string => {
    const m = model();
    return m && (m.server || m.local?.problem) ? sayState(m, state()!) : t(`chat.run.${where() as "gpu" | "part" | "cpu" | "loading" | "failed" | "off"}`);
  };
  /** The model this chat had is not in the menu any more: said once, in one line. */
  const moved = (): string | null => {
    const { model: now, from } = chatModel();
    if (!from || !now) return null;
    const files = languageModels()?.models ?? [];
    const old = files.find((m) => from === `local/${m.id}`)?.name ?? modelName(from.slice(from.indexOf("/") + 1));
    return t("chat.model_moved", { old, now: shortName(now) });
  };
  const [modelsOpen, setModelsOpen] = createSignal(false);
  let modelSpot: HTMLDivElement | undefined;
  createEffect(() => {
    if (modelsOpen()) onCleanup(dismissable({ close: () => setModelsOpen(false), inside: (el) => !!modelSpot?.contains(el) }));
  });
  const send = (): void => {
    const q = question();
    if (!q.trim() || asking() || noneTicked()) return;
    setQuestion("");
    void ask(q).then(() => loadChats(props.paper.id));
  };
  /** The papers could not answer: ask outside sources (the click allows the network). */
  const askOutside = async (q: string): Promise<void> => {
    if (asking()) return;
    if (!network().allowed) await setNetwork({ allowed: true });
    await ask(q, true);
    void loadChats(props.paper.id);
  };
  /** Web on is the person allowing the network (design §17.18). */
  const toggleWeb = async (): Promise<void> => {
    const on = !web();
    if (on && !network().allowed) await setNetwork({ allowed: true });
    setWeb(on);
    input?.focus();
  };
  const pick = (s: PaperScope | null): void => {
    setAboutOpen(false);
    newChat();
    chooseScope(s);
    input?.focus();
  };
  const onKey = (e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }): void => {
    if (sends(e)) {
      e.preventDefault();
      send();
      return;
    }
    // Ctrl+Enter while Enter sends: a new line (a text box adds none by itself).
    if (e.key === "Enter" && primary(e) && !e.isComposing) {
      e.preventDefault();
      const el = e.currentTarget;
      el.setRangeText("\n", el.selectionStart, el.selectionEnd, "end");
      setQuestion(el.value);
    }
    if (e.key === "Escape" && aboutOpen()) setAboutOpen(false);
  };

  const PaperChip = (p: { c: Cite }): JSX.Element => <PlaceChip page={p.c.page} label={chipLabel(p.c)} tip={p.c.quote} onClick={() => props.onCite(p.c)} />;
  const WebChip = (p: { w: WebSource; long?: boolean }): JSX.Element => (
    <button type="button" class="web-chip" data-tip={`${p.w.title} — ${p.w.quote}`} onClick={() => p.w.url && void openExternal(p.w.url)}>
      <Icon name="globe" size={12} />
      <span>{p.long ? `${p.w.source} · ${p.w.title}` : p.w.source}</span>
    </button>
  );

  /** The answer with its cites as chips. */
  const Answer = (p: { turn: ChatTurn }): JSX.Element => {
    const webs = (): WebSource[] => p.turn.web ?? [];
    const citeChips = (ns: number[]): JSX.Element => (
      <For each={ns}>
        {(n) => {
          const c = p.turn.cites.find((x) => x.n === n);
          if (c) return <PaperChip c={c} />;
          const w = webs().find((x) => x.n === n);
          return w ? <WebChip w={w} /> : null;
        }}
      </For>
    );
    const ordered = (): Cite[] => chipsByPage(p.turn.cites);
    const status = (): string | null => {
      switch (p.turn.status) {
        case "cannot_answer":
          return t(p.turn.mode === "quick_read" ? "chat.not_found_quick" : "chat.not_found");
        case "partly":
          return t("chat.partly");
        case "unsupported":
          if (p.turn.fault) return t("chat.fault", { why: sayWhy(p.turn.fault) });
          return p.turn.model ? t("chat.unsupported") : t("chat.no_model");
        case "stopped":
          return t("chat.stopped");
        default:
          return null;
      }
    };
    /** Why the tables could not be read, when the answer may be missing something for it. */
    const blind = (): string | undefined => (p.turn.status === "supported" ? undefined : (p.turn.looked ?? []).find((l) => l.tool === "table" && l.reason && !l.unsure)?.reason ?? undefined);
    return (
      <div class="chat-answer ai-text" data-status={p.turn.status}>
        <Show when={p.turn.mode === "quick_read" && p.turn.status !== "outside"}>
          <p class="chat-mode-label" data-tip={t("chat.mode_quick_tip")}>
            <Icon name="zap" size={14} />
            {t("chat.from_quick")}
          </p>
        </Show>
        <Show when={p.turn.mode === "understanding" && p.turn.status !== "outside"}>
          <p class="chat-mode-label" data-tip={t("chat.mode_understanding_tip")}>
            <Icon name="brain" size={14} />
            {t("chat.from_understanding")}
          </p>
        </Show>
        <Show when={p.turn.status === "outside"}>
          <p class="chat-outside-label" data-tip={t("chat.outside_note")}>
            <Icon name="cloud" size={14} />
            {t("chat.outside")}
          </p>
          <Show
            when={webs().length > 0}
            fallback={
              <>
                <RichText text={p.turn.answer} cite={(ns) => <sup class="chat-outside-n">[{ns.join(", ")}]</sup>} />
                <ol class="chat-outside-sources">
                  <For each={p.turn.outside}>
                    {(o) => (
                      <li>
                        <Show when={o.url} fallback={o.title}>
                          {(u) => (
                            <button type="button" class="link-button" onClick={() => void openExternal(u())}>
                              {o.title}
                            </button>
                          )}
                        </Show>
                      </li>
                    )}
                  </For>
                </ol>
                <p class="explain-status muted">{t("chat.outside_note")}</p>
              </>
            }
          >
            <RichText text={p.turn.answer} cite={citeChips} markUncited />
          </Show>
        </Show>
        <Show when={p.turn.status !== "cannot_answer" && p.turn.status !== "outside" && p.turn.answer}>
          <RichText text={p.turn.answer} cite={citeChips} markUncited={p.turn.status !== "unsupported"} />
        </Show>
        <Show when={blind()}>{(why) => <p class="chat-status muted">{t("chat.tables_unread", { reason: why() })}</p>}</Show>
        <Show when={status()}>
          <p class="chat-status muted" role="status">
            {status()}
            <Show when={p.turn.status === "cannot_answer"}>
              {" "}
              <button type="button" class="link-button" data-tip={t("chat.ask_outside_tip")} disabled={!!asking()} onClick={() => void askOutside(p.turn.question)}>
                <Icon name="cloud" size={14} />
                {t("chat.ask_outside")}
              </button>
            </Show>
            <Show when={p.turn.status === "unsupported" && !p.turn.model}>
              {" "}
              <button type="button" class="link-button" onClick={() => openSettings("llm")}>
                {t("explain.open_settings")}
              </button>
            </Show>
          </p>
        </Show>
        <Show when={ordered().length > 0 || webs().length > 0}>
          <div class="chat-sources">
            <Show when={ordered().length > 0}>
              <div class="chat-sources-group explain-evidence">
                <span class="chat-sources-label">{t("chat.from_papers")}</span>
                <For each={ordered()}>{(c) => <PaperChip c={c} />}</For>
              </div>
            </Show>
            <Show when={webs().length > 0}>
              <div class="chat-sources-group web">
                <span class="chat-sources-label">{t("chat.from_web")}</span>
                <For each={webs()}>{(w) => <WebChip w={w} long />}</For>
              </div>
            </Show>
          </div>
        </Show>
        <Show when={p.turn.model}>
          <p class="explain-status muted">{t("explain.generated", { model: p.turn.model ?? "" })}</p>
        </Show>
        <Show when={p.turn.answer && p.turn.status !== "cannot_answer"}>
          <div class="row chat-actions">
            <IconButton
              icon="copy"
              size="sm"
              label={t("chat.copy")}
              onClick={() => copyText(plain(p.turn.answer), t("explain.copied"))}
            />
            <Show when={p.turn.cites[0]}>
              {(c) => (
                <IconButton
                  icon="notebook-pen"
                  size="sm"
                  label={t("chat.pin")}
                  onClick={() => void quoteToNotes(c().paper, { text: plain(p.turn.answer), page: c().page, y: c().quads[0]?.p[0]?.y ?? 0 })}
                />
              )}
            </Show>
            <Button variant="quiet" onClick={() => (setQuestion(t("chat.more_question")), send())} disabled={!!asking()}>
              {t("chat.more")}
            </Button>
          </div>
        </Show>
      </div>
    );
  };

  return (
    <div class="chat-panel" onKeyDown={(e) => e.key === "Escape" && setAboutOpen(false)}>
      <div class="chat-head row">
        <button type="button" class="chat-scope" data-tip={t("chat.about")} aria-label={`${t("chat.about")}: ${scopeLabel()}`} aria-expanded={aboutOpen()} aria-haspopup="menu" onClick={() => (setListOpen(false), setAboutOpen(!aboutOpen()))}>
          <span class="chat-scope-label">{scopeLabel()}</span>
          <Icon name="chevron-down" size={12} />
        </button>
        <span class="grow" />
        <IconButton icon="messages-square" size="sm" label={t("chat.list")} pressed={listOpen()} onClick={() => (setAboutOpen(false), setListOpen(!listOpen()))} />
        <IconButton icon="plus" size="sm" label={t("chat.new")} onClick={() => (newChat(), chooseScope({ papers: [props.paper.id] }), setListOpen(false))} />
      </div>
      <Show when={aboutOpen()}>
        <div class="chat-menu chat-about" role="menu" aria-label={t("chat.about")}>
          <button type="button" role="menuitemradio" aria-checked={scope()?.papers?.length === 1} onClick={() => pick({ papers: [props.paper.id] })}>
            {t("chat.this_paper")}
          </button>
          <Show when={props.openPapers.length > 1}>
            <button type="button" role="menuitemradio" aria-checked={several() && !!scope()?.papers} onClick={() => pick({ papers: props.openPapers.map((p) => p.id) })}>
              {t("chat.open_papers")} ({props.openPapers.length})
            </button>
          </Show>
          <button type="button" role="menuitemradio" aria-checked={!scope()?.papers} onClick={() => pick(null)}>
            {t("chat.library")}
          </button>
        </div>
      </Show>
      <Show when={listOpen()}>
        <div class="chat-list">
          <Show when={chats().length > 0} fallback={<p class="muted">{t("chat.no_chats")}</p>}>
            <For each={chats()}>
              {(c) => (
                <div class="chat-row row" classList={{ active: chat()?.id === c.id }}>
                  <button type="button" class="chat-row-title" onClick={() => (void openChat(c.id), setListOpen(false))}>
                    <span>{c.title}</span>
                    <span class="muted">{t("chat.turns", { n: c.turns })}</span>
                  </button>
                  <IconButton icon="pencil" size="sm" label={t("chat.rename")} onClick={() => setRenaming({ id: c.id, title: c.title })} />
                  <IconButton icon="trash" size="sm" label={t("chat.remove")} onClick={() => setRemoving({ id: c.id, title: c.title })} />
                </div>
              )}
            </For>
          </Show>
        </div>
      </Show>
      <div class="chat-turns" aria-live="polite">
        <Show when={!chat()?.turns.length && !asking()}>
          <p class="muted chat-empty">{t("chat.empty")}</p>
        </Show>
        <For each={chat()?.turns ?? []}>
          {(turn) => (
            <div class="chat-turn">
              <p class="chat-question">{turn.question}</p>
              <Answer turn={turn} />
            </div>
          )}
        </For>
        <Show when={asking()}>
          {(a) => (
            <div class="chat-turn">
              <p class="chat-question">{a().question}</p>
              <div class="chat-answer ai-text">
                <ol class="chat-steps muted">
                  <For each={a().steps.slice(0, -1)}>
                    {(s) => (
                      <li>
                        <Icon name="check" size={12} />
                        <span>{s}</span>
                      </li>
                    )}
                  </For>
                  <li role="status">
                    <span class="spinner" aria-hidden="true" />
                    <span>{a().steps.at(-1)}…</span>
                  </li>
                </ol>
                <Show when={a().text}>
                  <RichText text={a().text} />
                </Show>
              </div>
            </div>
          )}
        </Show>
        <Show when={failure()}>{(f) => <p class="chat-status">{t("chat.failed", { reason: f() })}</p>}</Show>
        <div ref={end} />
      </div>
      <Show when={aiMissing("chat")}>
        <Show when={noneTicked()} fallback={<NoModel />}>
          <div class="no-model" role="note">
            <Icon name="message-circle" size={18} />
            <strong class="no-model-text">{t("chat.model_none")}</strong>
            <Button variant="primary" onClick={() => openSettings("llm")}>
              {t("chat.model_choose")}
            </Button>
          </div>
        </Show>
      </Show>
      <div class="chat-composer">
        <Show when={moved()}>{(line) => <p class="chat-moved" role="status">{line()}</p>}</Show>
        <div class="chat-ask" classList={{ busy: !!asking() }}>
          <textarea
            ref={input}
            class="chat-input"
            rows={1}
            value={question()}
            placeholder={several() ? t("chat.ask_papers") : t("chat.ask")}
            aria-label={t("chat.ask")}
            onInput={(e) => setQuestion(e.currentTarget.value)}
            onKeyDown={onKey}
          />
          <div class="chat-tools">
            <div class="chat-mode" role="radiogroup" aria-label={t("chat.mode")}>
              <For each={WAYS}>
                {(w) => (
                  <button type="button" role="radio" class="chat-mode-option" aria-checked={mode() === w.mode} data-tip={t(w.tip)} onClick={() => setMode(w.mode)}>
                    <Icon name={w.icon} size={14} />
                    <span>{t(w.label)}</span>
                  </button>
                )}
              </For>
            </div>
            {/* The same choice as a menu, shown in its place when the panel is narrow (chat.css). */}
            <button type="button" class="chat-mode-pick" aria-haspopup="menu" aria-expanded={openedMenu() === t("chat.mode")} aria-label={`${t("chat.mode")}: ${t(way().label)}`} data-tip={t(way().tip)} onClick={(e) => pickWay(e.currentTarget.getBoundingClientRect())}>
              <Icon name={way().icon} size={14} />
              <span>{t(way().label)}</span>
              <Icon name="chevron-down" size={12} />
            </button>
            <div class="chat-toggles" role="group">
              <button type="button" class="chat-toggle web" aria-pressed={web()} aria-label={t("chat.web")} data-tip={web() ? t("chat.web_on_tip") : t("chat.web_off_tip")} onClick={() => void toggleWeb()}>
                <Icon name="globe" size={15} />
                <span>{t("chat.web")}</span>
              </button>
            </div>
            <span class="grow" />
            {/* The menu stands on its button, in line with its right edge (chat.css). */}
            <div class="chat-model-spot" ref={modelSpot}>
              <button
                type="button"
                class="chat-model"
                aria-haspopup="menu"
                aria-expanded={modelsOpen()}
                aria-label={`${t("chat.model")}: ${model() ? shortName(model()!) : t("chat.no_model_short")}`}
                data-tip={noneTicked() ? t("chat.model_none") : aiMissing("chat") ? t("nomodel.title") : `${model() ? shortName(model()!) : t("chat.no_model_short")} · ${whereText()}`}
                onClick={() => {
                  setAboutOpen(false);
                  setModelsOpen(!modelsOpen());
                }}
              >
                <Show when={aiMissing("chat")} fallback={<RunDot state={where()} />}>
                  <Icon name="unplug" size={14} />
                </Show>
                <Show when={model() && state() && faulty(state()!)}>
                  <Fault m={model()!} s={state()!} />
                </Show>
                <span class="chat-model-name">{model() ? shortName(model()!) : t("chat.model")}</span>
                <Icon name="chevron-down" size={12} />
              </button>
              <Show when={modelsOpen()}>
                <div class="chat-menu chat-models" role="menu" aria-label={t("chat.model")}>
                  <For each={chatChoices(model()?.to ?? null, pickModel)} fallback={<p class="muted chat-models-run">{t(noneTicked() ? "chat.model_none" : "chat.no_model_short")}</p>}>
                    {(m) => (
                      <button
                        type="button"
                        role="menuitemradio"
                        aria-checked={m.chosen}
                        disabled={m.disabled}
                        data-tip={m.tip}
                        onClick={() => {
                          setModelsOpen(false);
                          m.pick();
                        }}
                      >
                        <Tile icon={m.icon} tint={placeOf(m.model)} />
                        <span class="chat-model-text">
                          <span>{m.name}</span>
                          <span class="muted">{m.where}</span>
                        </span>
                        <span class="ai-card-state">
                          <RunDot state={m.light ?? (m.model.local?.problem ? "failed" : m.model.local?.id === runtimeStatus()?.model ? runHere() : "off")} />
                          <Fault m={m.model} s={m.state} />
                        </span>
                        <span class="chat-model-check">
                          <Show when={m.chosen}>
                            <Icon name="check" size={16} />
                          </Show>
                        </span>
                      </button>
                    )}
                  </For>
                  <button
                    type="button"
                    role="menuitem"
                    class="chat-models-choose"
                    onClick={() => {
                      setModelsOpen(false);
                      openSettings("llm");
                    }}
                  >
                    <Icon name="settings" size={16} />
                    <span>{t("chat.model_choose")}</span>
                  </button>
                </div>
              </Show>
            </div>
            <Show
              when={asking()}
              fallback={
                <button type="button" class="chat-send" aria-label={t("chat.send")} data-tip={sendKey() === "enter" ? t("chat.hint_enter") : t("chat.hint_ctrl")} disabled={!question().trim() || noneTicked()} onClick={send}>
                  <Icon name="arrow-up" size={18} />
                </button>
              }
            >
              <button type="button" class="chat-send stop" aria-label={t("chat.stop")} data-tip={t("chat.stop")} onClick={stopAnswer}>
                <Icon name="square" size={12} />
              </button>
            </Show>
          </div>
        </div>
        <p class="chat-hint">{sendKey() === "enter" ? t("chat.hint_enter") : t("chat.hint_ctrl")}</p>
      </div>
      <Show when={removing()}>
        {(r) => (
          <Dialog
            title={t("chat.remove")}
            onCancel={() => setRemoving(null)}
            actions={
              <>
                <Button variant="quiet" onClick={() => setRemoving(null)}>
                  {t("common.cancel")}
                </Button>
                <Button variant="danger" onClick={() => void removeChat(r().id).then(() => setRemoving(null))}>
                  {t("common.delete")}
                </Button>
              </>
            }
          >
            <p>{t("chat.remove_ask", { title: r().title })}</p>
          </Dialog>
        )}
      </Show>
      <Show when={renaming()}>
        {(r) => (
          <Dialog
            title={t("chat.rename")}
            onCancel={() => setRenaming(null)}
            actions={
              <Button onClick={() => void renameChat(r().id, r().title).then(() => setRenaming(null))} disabled={!r().title.trim()}>
                {t("common.ok")}
              </Button>
            }
          >
            <input class="ep-input" value={r().title} aria-label={t("chat.rename")} onInput={(e) => setRenaming({ ...r(), title: e.currentTarget.value })} />
          </Dialog>
        )}
      </Show>
    </div>
  );
}
