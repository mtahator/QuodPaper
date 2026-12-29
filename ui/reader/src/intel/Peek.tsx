// The popover that shows a figure, table, equation, region or reference in place (P1.M4.LNK.3,
// OBJ.5, EQ.3, TAB.2; the citation card of P1.M6.UI.4). One at a time; Esc or a click elsewhere closes it; "Go to" moves the view
// and Back returns to the sentence.

import type { BlobRef, DocObject, Equation, EquationCheck, EquationDoubt, Reference, RegionHit } from "@quodpaper/bindings";
import { Button, Card, Icon, IconButton, type IconName, type MessageKey, Skeleton, showToast, t, type DismissOptions, Popover, paper } from "@quodpaper/kit";
import { For, type JSX, Show, createEffect, createResource, createSignal, on, onCleanup } from "solid-js";

import { aiMissing, canExplain, equationsNow, explain, languageModels } from "../assistant/explain";
import { bus, renderUrl } from "../host";
import { quoteToNotes } from "../notes/state";
import { type Entry, byline, openPaper, referencesOf } from "../references/state";
import { WorkView } from "../references/WorkView";
import { copyPart, kindOf, nameOf } from "./objects";
import { MentionPeek } from "./MentionPeek";
import { undoOverride } from "./review";
import { titleOf } from "../library";
import { openPapers } from "../shell/session";
import { pageColors } from "../viewer/Viewer";
import { pin as pinTo } from "./pins";
import { hoverLeave, hoverStay, modelReady, type Peek, peek, setPeek, setTableOpen, tableOpen, typedLatex } from "./state";
import { openSettings } from "../shell/settings-page";
import { TableView } from "./TableView";
import { CheckWithModel } from "./CheckWithModel";
import { EditLatex } from "./EditLatex";
import { AsRead, enlarged } from "./AsRead";
import { PickReading } from "./PickReading";
import { TermPeek } from "./TermPeek";
import { copyLatex } from "./copy-latex";
import { cardClosed, confirmLatex, looker } from "./enhance";
import { copyText, copying } from "../text/copy";

const W = 420;
const H = 360;
/** The status line under the pages. */
const BOTTOM = 30;

/** Height of a card that may not lie over its place: what the larger side has. */
function heightBeside(at: DOMRect): number {
  const gap = 16;
  return Math.max(120, Math.min(H, Math.floor(Math.max(window.innerHeight - BOTTOM - at.bottom, at.top) - gap)));
}

const KIND: Record<string, { icon: IconName; label: () => string }> = {
  figure: { icon: "image", label: () => t("intel.figure") },
  table: { icon: "table", label: () => t("intel.table") },
  equation: { icon: "sigma", label: () => t("intel.equation") },
  heading: { icon: "list-tree", label: () => t("intel.section") },
  caption: { icon: "image", label: () => t("intel.figure") },
};

const refsCache = new Map<string, Promise<Reference[]>>();
function plainReferences(file: BlobRef): Promise<Reference[]> {
  let p = refsCache.get(file.hash);
  if (!p) {
    p = bus("document.references", { file }).catch(() => []);
    refsCache.set(file.hash, p);
  }
  return p;
}

/** Pin a card with the title of the paper it is from (pins are seen in every paper). */
const pin = (paper: string, p: Parameters<typeof pinTo>[1]): void => pinTo(paper, p, titleOf(openPapers().find((x) => x.id === paper)) || undefined);

export function PeekHost(props: { paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  let box: HTMLDivElement | undefined;
  const dismiss: DismissOptions = {
    close: () => setPeek(null),
    inside: (el) => !!box?.contains(el) || !!el.closest(".mention"),
    // Settings opened from the card lie over it: Esc is theirs first.
    blocked: (e) => !!tableOpen() || typedLatex() || (e.type === "keydown" && !!document.querySelector(".ep-scrim, .ep-menu")),
    // Scrolling or zooming the page closes a hover popover (design language §17.7).
    // Scrolling what is in it does not.
    scrolled: (e) => !!peek()?.hover && !(e.target instanceof Node && box?.contains(e.target)) && (e.type === "wheel" || (e.target instanceof HTMLElement && e.target.classList.contains("scroller"))),
  };
  return (
    <>
    <Show when={tableOpen()} keyed>
      {(o) => <TableView file={o.file} object={o.object} ask={o.ask} onClose={() => setTableOpen(null)} />}
    </Show>
    <Show when={peek()} keyed>
      {(p) => (
        <Popover
          class="peek"
          anchor={p.at}
          size={{ w: W, h: p.beside ? heightBeside(p.at) : H }}
          sized
          where={{ prefer: ["below", "above"] }}
          bars={{ bottom: BOTTOM }}
          dismiss={dismiss}
          ref={(el) => {
            box = el;
            // After the popover has noted who had the focus: Esc gives it back.
            if (p.beside) window.setTimeout(() => el.isConnected && el.focus({ preventScroll: true }), 0);
          }}
          tabindex={p.beside ? -1 : undefined}
          onPointerEnter={hoverStay}
          onPointerLeave={() => p.hover && hoverLeave()}
        >
          {p.kind === "citation" ? (
            <CitationPeek p={p} paper={props.paper} goTo={props.goTo} />
          ) : p.kind === "mention" ? (
            <MentionPeek
              p={p}
              paper={props.paper}
              show={(object) => <RegionPeek p={{ kind: "object", at: p.at, file: p.file, object, mention: p.mention }} paper={props.paper} goTo={props.goTo} />}
            />
          ) : p.kind === "symbol" ? (
            <SymbolPeek p={p} paper={props.paper} goTo={props.goTo} />
          ) : p.kind === "term" ? (
            <TermPeek paper={p.paper} term={p.term} goTo={props.goTo} />
          ) : p.kind === "loading" ? (
            <Card title={p.title} icon="image" onClose={() => setPeek(null)} closeLabel={t("common.close")}>
              <Skeleton lines={4} />
            </Card>
          ) : (
            <RegionPeek p={p} paper={props.paper} goTo={props.goTo} />
          )}
        </Popover>
      )}
    </Show>
    </>
  );
}

function CitationPeek(props: { p: Extract<Peek, { kind: "citation" }>; paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  // What the Knowledge engine knows of each entry (UI.4); the reference list of the file when it
  // cannot say (no library open).
  const [refs] = createResource(() => referencesOf(props.paper));
  const [plain] = createResource(() => plainReferences(props.p.file));
  const entries = (): Entry[] => (refs() ?? []).filter((r) => props.p.marker.entries.includes(r.index));
  const [picked, setPicked] = createSignal<number | null>(null);
  const goTo = (page: number, y: number): void => (setPeek(null), props.goTo(page, y));
  const open = (id: string): void => (setPeek(null), openPaper(id));
  // A correction made with the language model: a sparkles mark, its reason, and Undo.
  const review = props.p.marker.review;
  // The entries as printed, pinned at the side of the page (plan C4).
  const pinIt = (): void => {
    const list = entries().length > 0 ? entries() : (plain() ?? []).filter((r) => props.p.marker.entries.includes(r.index));
    const first = list[0];
    pin(props.paper, { title: props.p.marker.text, icon: "quote", page: first?.page ?? 1, y: Math.max(0, (first?.rect.y0 ?? 0) - 40), text: list.map((r) => r.text).join("\n\n") });
    setPeek(null);
  };
  const reviewFooter = review ? (
    <div class="link-review" title={review.why}>
      <Icon name="sparkles" size={14} />
      <span class="muted small">
        {review.verdict === "unsure" ? t("links.not_sure") : review.verdict === "added" ? t("links.added_by_model") : t("links.changed_by_model")}
        <Show when={review.why}> — {review.why}</Show>
      </span>
      <span class="ep-spacer" />
      <Button variant="quiet" icon="undo-2" onClick={() => (setPeek(null), void undoOverride(props.p.file, review.id).catch(() => showToast(t("links.undo_failed"))))}>
        {review.verdict === "unsure" ? t("links.keep") : t("links.undo")}
      </Button>
    </div>
  ) : undefined;
  return (
    <Card
      title={props.p.marker.text}
      icon="quote"
      onClose={() => setPeek(null)}
      closeLabel={t("common.close")}
      footer={
        <>
          {reviewFooter}
          <span class="ep-spacer" />
          <IconButton icon="pin" size="sm" label={t("pin.action")} onClick={pinIt} />
        </>
      }
    >
      <Show when={refs() && plain()} fallback={<Skeleton lines={3} />}>
        <Show
          when={entries().length > 0}
          fallback={
            <ul class="peek-refs">
              <For each={(plain() ?? []).filter((r) => props.p.marker.entries.includes(r.index))}>
                {(r) => (
                  <li>
                    <p>{r.text}</p>
                    <Button variant="quiet" icon="arrow-right" onClick={() => goTo(r.page, Math.max(0, r.rect.y0 - 40))}>
                      {t("intel.go_to")}
                    </Button>
                  </li>
                )}
              </For>
            </ul>
          }
        >
          <Show
            when={entries().length === 1 || picked() !== null}
            fallback={
              <ul class="peek-refs ref-choices">
                <For each={entries()}>
                  {(r) => (
                    <li>
                      <button type="button" class="work-row" onClick={() => setPicked(r.index)}>
                        <span class="work-row-title">
                          <Show when={r.label}>{(l) => <span class="muted">[{l()}] </span>}</Show>
                          {r.work?.title ?? r.text}
                        </span>
                        <Show when={r.work}>{(w) => <span class="muted small">{byline(w())}</span>}</Show>
                      </button>
                    </li>
                  )}
                </For>
              </ul>
            }
          >
            <Show when={entries().find((r) => r.index === (picked() ?? entries()[0]?.index))} keyed>
              {(r) => (
                <>
                  <Show when={entries().length > 1}>
                    <button type="button" class="link-button small" onClick={() => setPicked(null)}>
                      {t("refs.back_to_list", { n: entries().length })}
                    </button>
                  </Show>
                  <WorkView paper={props.paper} entry={r} eager onOpenPaper={open} onGoTo={goTo} />
                </>
              )}
            </Show>
          </Show>
        </Show>
      </Show>
    </Card>
  );
}

/** A symbol the paper defines: its meaning word for word, where it is said, and Pin. */
function SymbolPeek(props: { p: Extract<Peek, { kind: "symbol" }>; paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  const s = (): Extract<Peek, { kind: "symbol" }>["symbol"] => props.p.symbol;
  return (
    <Card
      title={s().printed}
      icon="sigma"
      onClose={() => setPeek(null)}
      closeLabel={t("common.close")}
      footer={
        <>
          <Button icon="arrow-right" onClick={() => (setPeek(null), props.goTo(s().page, 0))}>
            {t("symbol.go_to", { page: s().page })}
          </Button>
          <span class="ep-spacer" />
          <IconButton
            icon="pin"
            size="sm"
            label={t("pin.action")}
            onClick={() => (pin(props.paper, { title: s().printed, icon: "sigma", page: s().page, y: 0, text: s().meaning }), setPeek(null))}
          />
        </>
      }
    >
      <div class="symbol-peek">
        {/* MathML drawn by the Understanding engine: well-formed and escaped. */}
        <span class="symbol-math" innerHTML={s().preview} />
        <p>{s().meaning}</p>
        <p class="muted">{t("symbol.said_on", { page: s().page })}</p>
      </div>
    </Card>
  );
}

/** Whether the LaTeX is proven to be what is printed, or is to be compared with the picture. */
function EquationMark(props: { check?: EquationCheck | undefined; likely?: boolean | undefined; why?: EquationDoubt | null | undefined; confirmed?: boolean | undefined; edited?: boolean | undefined; corrected?: boolean | undefined; by?: string | null | undefined }): JSX.Element {
  const sure = (): boolean => props.check === "sure";
  const mark = (): "confirmed" | "sure" | "likely" | "open" => (props.confirmed ? "confirmed" : sure() ? "sure" : props.likely ? "likely" : "open");
  const tip = (): MessageKey => (props.confirmed ? "confirm.tip" : sure() ? "intel.latex_sure_tip" : props.likely ? "intel.latex_likely_tip" : props.edited ? "edit.not_proven_tip" : "intel.latex_not_proven_tip");
  const says = (): string => (props.confirmed ? t("confirm.by_you") : sure() ? t("intel.latex_sure") : props.likely ? t("intel.latex_likely") : props.why ? t("intel.latex_doubt", { why: t(`doubt.${props.why}` as MessageKey) }) : t("intel.latex_not_proven"));
  return (
    <p class="equation-mark">
      <span class="state-mark" data-mark={mark()} data-tip={t(tip())}>
        <Icon name={mark() === "likely" ? "check" : mark() !== "open" ? "circle-check" : props.edited ? "pencil" : "circle-alert"} size={14} /> {says()}
      </span>
      <Show when={props.edited}>
        <span class="muted small edited-mark">{t("edit.by_you")}</span>
      </Show>
      <Show when={props.by}>{(model) => <span class="muted small">{t(props.corrected ? "intel.latex_corrected" : "intel.latex_looked", { model: model() })}</span>}</Show>
    </p>
  );
}

/** What to do with a reading that is not proven, in one line. */
function CompareLine(props: { looked: boolean }): JSX.Element {
  return (
    <p class="small compare-line">
      {t("compare.look")} {t("compare.tick")}{" "}
      <Show when={!props.looked} fallback={t("compare.looked")}>
        <Show
          when={looker()}
          fallback={
            <Show when={languageModels()} fallback={t("compare.edit")}>
              <button type="button" class="link-button" onClick={() => (setPeek(null), openSettings("llm"))}>
                {t(equationsNow().is === "off" ? "compare.off" : "compare.connect")}
              </button>
            </Show>
          }
        >
          {t("compare.enhance")}
        </Show>
      </Show>
    </p>
  );
}

function RegionPeek(props: { p: Exclude<Peek, { kind: "citation" } | { kind: "loading" } | { kind: "term" } | { kind: "mention" } | { kind: "symbol" }>; paper: string; goTo: (page: number, y: number) => void }): JSX.Element {
  let image: HTMLImageElement | undefined;
  const request = (): { page: number; rect?: unknown; point?: unknown } => {
    const p = props.p;
    if (p.kind === "object") return { page: p.object.rect.page, rect: p.object.rect };
    const r = p.rect;
    return r.x1 - r.x0 < 1 && r.y1 - r.y0 < 1 ? { page: p.page, point: { x: r.x0, y: r.y0 } } : { page: p.page, rect: { page: p.page, ...r } };
  };
  const cut = (): Promise<RegionHit> => {
    const q = request();
    const colors = pageColors();
    return bus("document.region", { file: props.p.file, page: q.page, ...(q.rect ? { rect: q.rect as RegionHit["rect"] } : {}), ...(q.point ? { point: q.point as { x: number; y: number } } : {}), width_px: 840, ...(colors ? { colors } : {}) });
  };
  const [hit] = createResource(async (): Promise<RegionHit | { error: string }> => {
    try {
      return await cut();
    } catch (e) {
      return { error: String((e as Error).message ?? e) };
    }
  });
  // Only the picture is cut again when the colours of the paper change: what is being typed stays.
  const [recoloured, setRecoloured] = createSignal<string | null>(null);
  createEffect(on(paper, () => void cut().then((h) => setRecoloured(h.image.hash), () => undefined), { defer: true }));
  const picture = (h: RegionHit): string => renderUrl(recoloured() ?? h.image.hash);
  const object = (): DocObject | null | undefined => {
    const h = hit();
    return h && "rect" in h ? h.object : props.p.kind === "object" ? props.p.object : null;
  };
  const kind = (): { icon: IconName; label: () => string } => KIND[object()?.kind ?? ""] ?? { icon: "square", label: () => t("intel.region") };
  const [eq, { mutate: setEq }] = createResource(
    () => (object()?.kind === "equation" ? object() : null),
    (o) => bus("document.equation", { file: props.p.file, object: { page: o.rect.page, id: o.id } }).catch(() => null),
  );
  onCleanup(() => cardClosed(props.p.file));
  const [editing, setEditing] = createSignal(!!props.p.edit);
  const [confirming, setConfirming] = createSignal(false);
  /** The tick: the LaTeX that is on screen, and no other, or none any more. */
  const confirm = async (): Promise<void> => {
    const e = eq();
    if (!e?.latex || confirming()) return;
    setConfirming(true);
    await confirmLatex(props.p.file, e, e.confirmed ? null : e.latex).then(setEq, (x: unknown) => showToast(t("confirm.failed", { reason: String((x as Error).message ?? x) })));
    setConfirming(false);
  };
  const title = (): string => {
    const o = object();
    return o ? nameOf(o) : kind().label();
  };
  // Explain what is shown: the object, or the region that was picked.
  const explainIt = (h: RegionHit): void => {
    const o = object();
    const at = props.p.kind === "object" ? props.p.at : (image?.getBoundingClientRect() ?? props.p.at);
    setPeek(null);
    void explain({
      paper: props.paper,
      file: props.p.file,
      page: h.rect.page,
      y: h.rect.y0,
      at,
      title: title(),
      kind: o ? kindOf(o) : "here",
      ...(o ? { object: o.id } : { rect: h.rect }),
    });
  };
  return (
    <Card
      title={title()}
      icon={kind().icon}
      meta={object() ? `${t("viewer.page_box")} ${object()?.rect.page}` : ""}
      onClose={() => setPeek(null)}
      closeLabel={t("common.close")}
      footer={
        <Show when={hit() && "rect" in (hit() as object) ? (hit() as RegionHit) : null}>
          {(h) => (
            <>
              <Show when={props.p.kind === "object"}>
                <Button variant="quiet" icon="arrow-right" onClick={() => (setPeek(null), props.goTo(h().rect.page, Math.max(0, h().rect.y0 - 40)))}>
                  {t("intel.go_to")}
                </Button>
              </Show>
              <span class="ep-spacer" />
              <Show when={object()?.kind === "equation" && eq()?.latex}>
                <IconButton class="confirm-tick" icon="circle-check" size="sm" label={t(eq()?.confirmed ? "confirm.off" : "confirm.set")} pressed={!!eq()?.confirmed} disabled={editing()} onClick={() => void confirm()} />
              </Show>
              <Show when={canExplain() || aiMissing()}>
                <IconButton icon="sparkles" size="sm" label={t("explain.action")} onClick={() => explainIt(h())} />
              </Show>
              <IconButton
                icon="pin"
                size="sm"
                label={t("pin.action")}
                onClick={() => {
                  const o = object();
                  pin(props.paper, { title: title(), icon: kind().icon, page: h().rect.page, y: Math.max(0, h().rect.y0 - 40), file: props.p.file, rect: h().rect, ...(o?.text && o.kind !== "equation" ? { text: o.text } : {}) });
                  setPeek(null);
                }}
              />
              <Show when={object()?.kind === "table" ? object() : null}>
                {(o) => <IconButton icon="table" size="sm" label={t("intel.open_table")} onClick={() => setTableOpen({ file: props.p.file, object: o(), ask: false })} />}
              </Show>
              <Show when={object()?.kind === "equation"}>
                <IconButton
                  icon="sigma"
                  size="sm"
                  label={eq()?.latex ? t("intel.copy_latex") : (eq()?.note ?? t("intel.copy_latex"))}
                  disabled={!eq()?.latex}
                  onClick={() => {
                    const [o, e] = [object(), eq()];
                    if (o && e) copyLatex({ paper: props.paper, file: props.p.file, object: o, at: props.p.at }, e);
                  }}
                />
              </Show>
              <IconButton icon="copy" size="sm" label={t("intel.copy_text")} disabled={!h().text} onClick={() => copyText(h().text, t("intel.copied_text"))} />
              <IconButton icon="image" size="sm" label={t("intel.copy_image")} onClick={() => copying(() => copyPart(props.p.file, h().rect), t("intel.copied_image"))} />
              <IconButton
                icon="notebook-pen"
                size="sm"
                label={t("notes.add_to_notes")}
                onClick={() => {
                  setPeek(null);
                  void quoteToNotes(props.paper, { text: object()?.text ?? h().text, page: h().rect.page, y: h().rect.y0 });
                }}
              />
            </>
          )}
        </Show>
      }
    >
      <Show when={hit()} fallback={<Skeleton lines={5} />}>
        {(h) => (
          <Show when={"rect" in h() ? (h() as RegionHit) : null} fallback={<p class="muted">{t("intel.nothing_here")}</p>}>
            {(r) => (
              <>
                <Show when={object()?.kind === "equation" && eq()?.latex && eq()?.check !== "sure" && !eq()?.other && !eq()?.edited && !eq()?.confirmed && !editing()}>
                  <CompareLine looked={!!eq()?.looked_by && !eq()?.half_looked} />
                </Show>
                <Show when={object()?.kind === "equation"} fallback={<img class="peek-image" ref={image} src={picture(r())} alt={title()} />}>
                  <figure class="compared">
                    <figcaption class="muted small">{t("compare.page")}</figcaption>
                    <img class="peek-image" ref={image} src={picture(r())} alt={title()} style={{ width: `${Math.round((r().rect.x1 - r().rect.x0) * enlarged(r().rect))}px` }} />
                  </figure>
                </Show>
                <Show when={object()?.kind === "equation"}>
                  <Show
                    when={!eq.loading}
                    fallback={<p class="muted small">{t("intel.reading_formula")}</p>}
                  >
                    <Show
                      when={editing() ? eq() : null}
                      fallback={
                        <>
                          <Show
                            when={eq()?.latex}
                            fallback={
                              <Show
                                when={modelReady("latex-ocr")}
                                fallback={
                                  <button type="button" class="link-button small" onClick={() => (setPeek(null), openSettings("models"))}>
                                    {t("intel.latex_offer")}
                                  </button>
                                }
                              >
                                <p class="muted small">{eq()?.note}</p>
                              </Show>
                            }
                          >
                            {(l) => (
                              <>
                                <Show
                                  when={eq()?.other && eq()?.check !== "sure" ? eq() : null}
                                  fallback={
                                    <>
                                      <figure class="compared" data-side="read">
                                        <figcaption class="muted small">{t("compare.read")}</figcaption>
                                        <AsRead latex={l()} scale={enlarged(r().rect)} />
                                      </figure>
                                      <EquationMark check={eq()?.check} likely={eq()?.likely} why={eq()?.why} confirmed={eq()?.confirmed} edited={eq()?.edited} corrected={eq()?.corrected} by={eq()?.looked_by} />
                                      <pre class="latex" aria-label={t("intel.latex")}>
                                        {l()}
                                      </pre>
                                    </>
                                  }
                                >
                                  {(e) => <PickReading file={props.p.file} equation={e()} scale={enlarged(r().rect)} onDone={(e: Equation) => setEq(e)} />}
                                </Show>
                                <Show when={eq()?.other && eq()?.check !== "sure" && (eq()?.confirmed || eq()?.likely)}>
                                  <EquationMark confirmed={eq()?.confirmed} likely={eq()?.likely} by={eq()?.looked_by} corrected={eq()?.corrected} />
                                </Show>
                              </>
                            )}
                          </Show>
                          <Show when={eq()?.check !== "sure" && (!eq()?.looked_by || eq()?.half_looked) && !eq()?.edited && !eq()?.confirmed && object()}>
                            {(o) => <CheckWithModel file={props.p.file} paper={props.paper} object={o()} onDone={(e: Equation) => setEq(e)} />}
                          </Show>
                          <Show when={eq()}>
                            <div>
                              <Button variant="quiet" icon="pencil" class="edit-open" onClick={() => setEditing(true)}>
                                {t("equation.edit")}
                              </Button>
                            </div>
                          </Show>
                        </>
                      }
                    >
                      {(e) => <EditLatex file={props.p.file} equation={e()} scale={enlarged(r().rect)} onDone={(now) => (now && setEq(now), setEditing(false))} />}
                    </Show>
                  </Show>
                </Show>
                <Show when={object()?.text && object()?.kind !== "equation"}>
                  <p class="peek-caption">{object()?.text}</p>
                </Show>
              </>
            )}
          </Show>
        )}
      </Show>
    </Card>
  );
}
