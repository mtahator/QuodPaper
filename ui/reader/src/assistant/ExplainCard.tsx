// The Explain card (design language §11, §17.13): next to what is explained, never over it; what
// code knows is there at once, the text streams below with Stop; what the check found, in words;
// chips to the passages; simpler or deeper; copy and pin to notes. The consent dialog for looking
// at pictures is here too.

import type { Basis, Evidence, ExplainDepth, ExplainStatus, UnitsCheck } from "@quodpaper/bindings";
import { Button, Card, Dialog, IconButton, t, dismissable, place } from "@quodpaper/kit";
import { For, Index, type JSX, Show, createEffect, createSignal, onCleanup, onMount, on } from "solid-js";

import { quoteToNotes } from "../notes/state";
import { canLook, closeExplain, explainAgain, explainCard, explainRunning, isSelection, languageModels, lookAt, lookQuestion, stopExplain } from "./explain";
import { needsModel } from "../shell/engine-call";
import { NoModel, why } from "../shell/NoModel";
import { chipsByPage } from "../shell/chips";
import { PlaceChip } from "../shell/PlaceChip";
import { Formula } from "../text/RichText";
import { copyText } from "../text/copy";
import { type Named, latexOf, symbolRuns } from "../text/symbols";

const W = 420;
/** Height kept free for the card when choosing a side. */
const ROOM = 260;
/** The selection bar may stand under a selection near the top of the window. */
const BAR = 48;
/** The top bar and the status line. */
const TOP = 56;
const BOTTOM = 34;

/** Below, above, right or left of what is explained; else in the corner. */
function beside(at: DOMRect, selection: boolean, win: { w: number; h: number }): JSX.CSSProperties {
  const w = Math.min(W, win.w - 16);
  // The bar over a selection stays free: it is above the words, or below them near the top.
  const barBelow = selection && at.top - BAR < 60;
  const anchor = { left: at.left, right: at.right, top: at.top - (selection && !barBelow ? BAR : 0), bottom: at.bottom + (barBelow ? BAR : 0) };
  const p = place(anchor, { w, h: ROOM }, { ...win, top: TOP, bottom: BOTTOM });
  const box = (c: JSX.CSSProperties, room: number): JSX.CSSProperties => ({ ...c, width: `${w}px`, "--room": `${Math.max(120, Math.round(room))}px` });
  if (p.side === "over") return box({ right: "16px", bottom: `${BOTTOM + 8}px` }, win.h - BOTTOM - TOP - 8);
  // Above, it stands on the words and grows upwards.
  if (p.side === "above") return box({ left: `${p.left}px`, bottom: `${win.h - p.top - ROOM}px` }, p.room);
  return box({ left: `${p.left}px`, top: `${p.top}px` }, p.room);
}

const FROM: Basis[] = ["caption", "text", "mentions", "words", "cells", "formula", "picture"];

/** "From the caption and the text." */
function basedOn(basis: Basis[]): string {
  const all = FROM.filter((b) => basis.includes(b)).map((b) => t(`explain.from.${b}`));
  const last = all.pop();
  if (!last) return "";
  return t("explain.from", { sources: all.length > 0 ? t("explain.from.and", { list: all.join(", "), last }) : last });
}

function units(u: UnitsCheck): string {
  if (u.result === "consistent") return t("explain.units.consistent");
  if (u.result === "inconsistent") return t("explain.units.inconsistent", { left: u.sides[0] ?? "", right: u.sides[1] ?? "" });
  if (u.unread) return t("explain.units.unread");
  return u.missing.length > 0 ? t("explain.units.unknown", { symbols: u.missing.join(", ") }) : "";
}

/** A sentence with the symbols in it drawn as in the paper. */
function WithSymbols(p: { text: string; symbols: readonly Named[] }): JSX.Element {
  return (
    <Index each={symbolRuns(p.text, p.symbols)}>
      {(r) => (
        <Show when={r().latex} fallback={r().text}>
          {(latex) => <Formula latex={latex()} display={false} plain={r().text} />}
        </Show>
      )}
    </Index>
  );
}

export function ExplainHost(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  let box: HTMLDivElement | undefined;
  // The card stays inside a window that changes its size.
  const size = () => ({ w: window.innerWidth, h: window.innerHeight });
  const [win, setWin] = createSignal(size());
  const resized = (): void => void setWin(size());
  onMount(() => {
    resized();
    window.addEventListener("resize", resized);
    onCleanup(() => window.removeEventListener("resize", resized));
    // A click (not a drag or a scroll) on the page closes it.
    const click = (e: MouseEvent): void => {
      const el = e.target as HTMLElement;
      if (e.detail === 1 && explainCard() && el.closest(".scroller")) closeExplain();
    };
    window.addEventListener("click", click, true);
    onCleanup(() => window.removeEventListener("click", click, true));
  });
  createEffect(
    on(
      () => !!explainCard(),
      (open) =>
        open &&
        onCleanup(
          dismissable({
            close: closeExplain,
            inside: (el) => !box || box.contains(el) || !!el.closest(".selection-bar, .scroller, .ep-dialog, .ep-scrim, .ep-menu"),
            // A dialog or a menu that is open closes first.
            blocked: (e) => e.type === "keydown" && (e.defaultPrevented || !!document.querySelector(".ep-scrim, .ep-menu")),
          }),
        ),
    ),
  );
  // Leaving the paper closes its card (and stops the answer).
  createEffect(() => {
    const c = explainCard();
    if (c && c.paper !== props.paper) closeExplain();
  });

  const c = explainCard;
  const answer = (): { model: string; status: ExplainStatus; evidence: Evidence[] } | undefined => c()?.result ?? c()?.about;
  const modelName = (): string => {
    const id = answer()?.model;
    return languageModels()?.models.find((m) => m.id === id)?.name ?? id ?? "";
  };
  const done = (): boolean => c()?.phase === "done";
  const status = (): string => {
    switch (c()?.phase) {
      case "looking":
        return "";
      case "starting":
        return t("explain.starting");
      case "draft":
        return t("explain.writing");
      case "checking":
        return t("explain.checking");
      case "stopped":
        return t("explain.stopped");
      case "done":
        return c()?.text ? t(`explain.${answer()?.status ?? "unchecked"}`) : "";
      default:
        return "";
    }
  };
  const chips = (): Evidence[] => chipsByPage(answer()?.evidence ?? []);
  const modelMissing = (): boolean => needsModel(c()?.error?.kind ?? "");
  /** The paper says nothing about it. */
  const nothing = (): string => {
    const k = c()?.kind;
    if (!done() || c()?.text || !c()?.about) return "";
    return t(k === "figure" || k === "table" ? `explain.nothing.${k}` : "explain.nothing.other");
  };
  const thing = () => {
    const s = c()?.subject;
    return s && !isSelection(s) ? s : null;
  };
  const isFigure = (): boolean => c()?.kind === "figure";
  const depths = (): ExplainDepth[] => (["simpler", "normal", "deeper"] as const).filter((d) => d !== c()?.depth);
  const leftOut = (): number => c()?.about?.left_out ?? 0;
  const anyAnswer = (): boolean => !!c()?.text && !explainRunning();

  return (
    <>
      <Show when={c()}>
        {(s) => (
          <div class="peek explain" ref={box} style={beside(s().at, s().kind === "selection", win())}>
            <Card title={s().title} icon="sparkles" onClose={closeExplain} closeLabel={t("common.close")}>
              <Show
                when={s().phase !== "failed"}
                fallback={
                  <div class="explain-failed">
                    <Show when={modelMissing()} fallback={<Show when={s().error}>{(e) => <p>{why(e())}</p>}</Show>}>
                      <NoModel leave={closeExplain} />
                    </Show>
                  </div>
                }
              >
                <Show when={s().symbols.length > 0}>
                  <table class="explain-symbols" aria-label={t("explain.symbols")}>
                    <thead>
                      <tr>
                        <th>{t("explain.symbol")}</th>
                        <th>{t("explain.meaning")}</th>
                        <th>{t("explain.unit")}</th>
                        <th />
                      </tr>
                    </thead>
                    <tbody>
                      <For each={s().symbols}>
                        {(y) => (
                          <tr>
                            <td>
                              <Show when={latexOf(y)} fallback={y.shown}>
                                {(latex) => <Formula latex={latex()} display={false} plain={y.shown} />}
                              </Show>
                            </td>
                            <td classList={{ muted: !y.meaning }}>{y.meaning ?? t("explain.not_explained")}</td>
                            <td>{y.unit ?? ""}</td>
                            <td>
                              <Show when={y.page}>
                                {(p) => (
                                  <PlaceChip page={p()} tip={y.quote ?? undefined} onClick={() => props.goTo(p(), y.y ?? 0)} />
                                )}
                              </Show>
                            </td>
                          </tr>
                        )}
                      </For>
                    </tbody>
                  </table>
                </Show>
                <Show when={s().text}>
                  <p class="explain-text">
                    <WithSymbols text={s().text} symbols={s().symbols} />
                  </p>
                </Show>
                <Show when={nothing()}>
                  <p class="explain-text">{nothing()}</p>
                </Show>
                <Show when={status()}>
                  <p class="explain-status muted" role="status">
                    <Show when={explainRunning() && !s().looking}>
                      <span class="spinner" aria-hidden="true" />
                    </Show>
                    {status()}
                  </p>
                </Show>
                <Show when={done() && s().about?.units}>
                  {(u) => (
                    <Show when={units(u())}>
                      <p class="explain-status" data-units={u().result}>
                        <span>
                          <WithSymbols text={units(u())} symbols={s().symbols} />
                        </span>
                      </p>
                    </Show>
                  )}
                </Show>
                <Show when={done() && s().text}>
                  <For each={s().about?.compare ?? []}>
                    {(e) => (
                      <p class="explain-status explain-compare">
                        <button type="button" class="link-button" onClick={() => props.goTo(e.page, e.y)}>
                          {t("explain.compare", { name: e.label ? t("explain.equation_name", { label: e.label }) : t("intel.equation"), page: e.page })}
                        </button>
                      </p>
                    )}
                  </For>
                </Show>
                <Show when={done() && leftOut() > 0}>
                  <p class="explain-status muted">{leftOut() === 1 ? t("explain.left_out.one") : t("explain.left_out.many", { n: leftOut() })}</p>
                </Show>
                <Show when={done() && s().text && s().about ? s().about : null}>
                  {(a) => (
                    <p class="explain-status muted">
                      {basedOn(a().based_on)}
                      <Show when={isFigure() && !s().seen && !s().looking}> {t("explain.not_looked")}</Show>
                    </p>
                  )}
                </Show>
                <Show when={done() && s().text && answer()}>
                  <p class="explain-status muted">{t("explain.generated", { model: modelName() })}</p>
                </Show>
                <Show when={done() && answer() && answer()?.status !== "unchecked" && chips().length > 0}>
                  <div class="explain-evidence">
                    <For each={chips()}>
                      {(e) => (
                        <PlaceChip page={e.page} tip={e.quote} onClick={() => props.goTo(e.page, e.y)} />
                      )}
                    </For>
                  </div>
                </Show>
                <Show when={s().looking || s().seen}>
                  <div class="explain-seen">
                    <strong>{t("look.seen")}</strong>
                    <Show when={s().looking?.text || s().seen?.text}>{(x) => <p>{x()}</p>}</Show>
                    <p class="explain-status muted" role="status">
                      <Show when={s().looking} fallback={t("look.seen_by", { model: s().seen?.model ?? "" })}>
                        <span class="spinner" aria-hidden="true" />
                        {t("look.looking")}
                      </Show>
                    </p>
                  </div>
                </Show>
                <Show when={s().error}>
                  {(e) => <p class="explain-status">{t("look.failed", { reason: e().message })}</p>}
                </Show>
                <div class="row explain-actions">
                  <Show when={explainRunning()}>
                    <Button variant="quiet" icon="x" onClick={stopExplain}>{t("explain.stop")}</Button>
                  </Show>
                  <Show when={!explainRunning() && isFigure() && canLook() ? thing() : null}>
                    {(th) => (
                      <Button variant="quiet" icon="eye" onClick={() => void lookAt(th())}>
                        {t(s().seen ? "look.again" : "look.action")}
                      </Button>
                    )}
                  </Show>
                  <Show when={done() && anyAnswer()}>
                    <For each={depths()}>
                      {(d) => (
                        <Button variant="quiet" onClick={() => void explainAgain(d)}>
                          {t(`explain.${d}`)}
                        </Button>
                      )}
                    </For>
                  </Show>
                  <Show when={anyAnswer()}>
                    <IconButton icon="copy" size="sm" label={t("annot.copy")} onClick={() => copyText(s().text, t("explain.copied"))} />
                    <IconButton icon="notebook-pen" size="sm" label={t("notes.add_to_notes")} onClick={() => void quoteToNotes(s().paper, { text: s().text, page: s().page, y: s().y })} />
                  </Show>
                </div>
              </Show>
            </Card>
          </div>
        )}
      </Show>
      <LookDialog />
    </>
  );
}

/** Asks once per paper whether its pictures may be looked at (§17.13). */
function LookDialog(): JSX.Element {
  return (
    <Show when={lookQuestion()} keyed>
      {(q) => (
        <Dialog
          title={t(q.total > 1 ? "look.title" : "look.title_one")}
          onCancel={() => q.answer(null)}
          actions={
            <Show
              when={q.total > 1}
              fallback={
                <>
                  <Button onClick={() => q.answer(null)}>{t("intel.not_now")}</Button>
                  <Button variant="primary" onClick={() => q.answer("this")}>{t("look.yes")}</Button>
                </>
              }
            >
              <Button onClick={() => q.answer(null)}>{t("intel.not_now")}</Button>
              <Button onClick={() => q.answer("all")}>{t("look.all", { n: q.total })}</Button>
              <Button variant="primary" data-autofocus onClick={() => q.answer("this")}>{t("look.this")}</Button>
            </Show>
          }
        >
          <p>{t("look.body", { model: languageModels()?.vision?.name ?? "" })}</p>
        </Dialog>
      )}
    </Show>
  );
}
