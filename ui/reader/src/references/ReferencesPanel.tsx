// References panel (P1.M6.UI.5–6, design §17.15): the paper's reference list with what is known
// of each; one click opens a cited paper that is in the library (or adds its free copy when the
// network is allowed); papers citing this one and related papers.

import type { Paper } from "@quodpaper/bindings";
import { Button, Icon, IconButton, t } from "@quodpaper/kit";
import { For, Index, type JSX, Show, createEffect, createMemo, createResource, createSignal, on } from "solid-js";

import { openExternal } from "../host";
import { type Entry, type Work, byline, citing, fetchCopy, findReferences, finding, gaveUp, googleScholar, known, matched, network, openPaper, referencesOf, related, search, setNetwork, stopFinding, whole } from "./state";
import { WorkView } from "./WorkView";

/** The open paper as sources know it: found by DOI or by its exact title. */
async function thisWork(p: Paper): Promise<Work | null> {
  const title = p.title ?? "";
  if (!p.doi && title.split(/\s+/).length < 3) return null;
  const found = await search(p.doi ?? title).catch(() => [] as Work[]);
  const norm = (s: string): string => s.toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();
  return found.find((w) => (p.doi && w.ids.doi === p.doi.toLowerCase()) || norm(w.title) === norm(title)) ?? null;
}

export function ReferencesPanel(props: { paper: Paper; onGoTo: (page: number, y: number | null) => void }): JSX.Element {
  // The paper is renewed with every change of it (a found title, a mark): only another one counts.
  const id = createMemo(() => props.paper.id);
  const [version, setVersion] = createSignal(0);
  const [refs] = createResource(
    () => [id(), version(), matched()] as const,
    ([paper]) => referencesOf(paper),
  );
  const [open, setOpen] = createSignal<number | null>(null);
  const [busy, setBusy] = createSignal<number | null>(null);
  const [failure, setFailure] = createSignal<string | null>(null);
  const [others, setOthers] = createSignal<{ kind: "citing" | "related"; works: Work[] } | null>(null);
  const [othersBusy, setOthersBusy] = createSignal(false);

  /** This paper's references are being found. */
  const lookingAll = createMemo(() => (finding()?.paper === props.paper.id ? finding() : null));
  const linked = (): number => (refs() ?? []).filter((r) => r.in_library || known(props.paper.id, r).resolved).length;
  const left = (): boolean => (refs() ?? []).some((r) => !known(props.paper.id, r).resolved && !known(props.paper.id, r).unknown);
  /** The finding gave up before the end of this paper's list: why. */
  const waitsFor = createMemo(() => (gaveUp()?.paper === props.paper.id && !lookingAll() && left() ? (gaveUp()?.why ?? null) : null));
  // At the end the list is read again: a paper found may be in the library.
  createEffect(on(() => !!lookingAll(), (now, before) => before && !now && setVersion(version() + 1), { defer: true }));

  createEffect(on(id, () => setOpen(null), { defer: true }));

  const openOne = async (r: Entry): Promise<void> => {
    if (r.in_library) return openPaper(r.in_library);
    const w = r.work;
    if (w?.open_access && w.links.pdf && network().allowed) {
      setBusy(r.index);
      setFailure(null);
      try {
        openPaper(await fetchCopy(w));
        setVersion(version() + 1);
      } catch (e) {
        setFailure((e as Error).message ?? String(e));
      } finally {
        setBusy(null);
      }
      return;
    }
    setOpen(open() === r.index ? null : r.index);
  };

  const showOthers = async (kind: "citing" | "related"): Promise<void> => {
    if (others()?.kind === kind) return void setOthers(null);
    setOthersBusy(true);
    setFailure(null);
    try {
      const w = await thisWork(props.paper);
      if (!w && kind === "related" && (props.paper.title ?? "").trim() !== "") {
        // No source knows the paper: papers on the subject of its title.
        setOthers({ kind, works: await related(whole({ title: props.paper.title ?? "" })) });
        return;
      }
      if (!w) {
        setOthers({ kind, works: [] });
        setFailure(t("refs.not_found_online"));
        return;
      }
      setOthers({ kind, works: await (kind === "citing" ? citing(w) : related(w)) });
    } catch (e) {
      setFailure((e as Error).message ?? String(e));
    } finally {
      setOthersBusy(false);
    }
  };

  return (
    <div class="refs-panel">
      <div class="refs-head row">
        <span class="muted small">{linked() > 0 ? t("refs.count_linked", { n: refs()?.length ?? 0, linked: linked() }) : t("refs.count", { n: refs()?.length ?? 0 })}</span>
        <span class="grow" />
        <Show when={network().allowed} fallback={<Button variant="quiet" icon="cloud" onClick={() => void setNetwork({ allowed: true }).then(() => findReferences(props.paper.id, true))} data-tip={t("refs.allow_tip")}>{t("refs.allow")}</Button>}>
          <Show when={lookingAll()} fallback={<Button variant="quiet" icon="cloud" disabled={!left()} onClick={() => findReferences(props.paper.id, true)} data-tip={t("refs.look_up_all_tip")}>{t("refs.look_up_all")}</Button>}>
            {(l) => (
              <Button variant="quiet" icon="x" onClick={stopFinding}>
                {t("refs.looking_up", { done: l().done, of: l().of })}
              </Button>
            )}
          </Show>
        </Show>
      </div>
      <Show when={network().allowed && waitsFor()}>
        {(why) => (
          <div class="refs-wait row" role="status">
            <span class="small">{t(why() === "wait" ? "refs.sources_wait" : "refs.sources_unreached", { found: linked(), of: refs()?.length ?? 0 })}</span>
            <span class="grow" />
            <Button variant="quiet" onClick={() => findReferences(props.paper.id, true)}>
              {t("refs.go_on")}
            </Button>
          </div>
        )}
      </Show>
      <div class="refs-others row">
        <Button variant="quiet" icon="arrow-up-right" aria-pressed={others()?.kind === "citing"} disabled={!network().allowed} onClick={() => void showOthers("citing")}>
          {t("refs.citing_this")}
        </Button>
        <Button variant="quiet" icon="network" aria-pressed={others()?.kind === "related"} disabled={!network().allowed} onClick={() => void showOthers("related")}>
          {t("refs.related")}
        </Button>
        <Show when={othersBusy()}>
          <span class="spinner" aria-hidden="true" />
        </Show>
      </div>
      <Show when={failure()}>{(f) => <p class="error small">{t("refs.failed", { reason: f() })}</p>}</Show>
      <Show when={others()}>
        {(o) => (
          <ul class="refs-list refs-others-list">
            <For each={o().works} fallback={<li class="muted small">{t("refs.none")}</li>}>
              {(w) => (
                <li>
                  <button type="button" class="work-row" disabled={!(w.links.page ?? w.links.doi)} onClick={() => void openExternal(w.links.page ?? w.links.doi ?? "")}>
                    <span class="work-row-title">{w.title}</span>
                    <span class="muted small">{byline(w)}</span>
                  </button>
                </li>
              )}
            </For>
          </ul>
        )}
      </Show>
      <Show when={refs()} fallback={<span class="spinner" aria-hidden="true" />}>
        <ul class="refs-list">
          <Index each={refs()} fallback={<li class="muted">{t("refs.no_list")}</li>}>
            {(entry) => {
              const r = (): Entry => known(props.paper.id, entry());
              const link = (): string | null => r().work?.links.doi ?? r().work?.links.page ?? null;
              return (
                <li classList={{ open: open() === entry().index }}>
                  <div class="work-line">
                    <button type="button" class="work-row" aria-expanded={open() === entry().index} onClick={() => void openOne(r())} data-tip={r().in_library ? t("refs.open_tip") : r().work?.open_access && network().allowed ? t("refs.add_tip") : undefined}>
                      <span class="work-row-title">
                        <Show when={entry().label}>{(l) => <span class="muted">[{l()}] </span>}</Show>
                        {r().work?.title ?? entry().text}
                      </span>
                      <span class="muted small">
                        <Show when={r().work}>{(w) => byline(w())}</Show>
                      </span>
                      <span class="refs-badges">
                        <Show when={r().in_library}>
                          <span class="chip ok">
                            <Icon name="book-open" size={12} /> {t("refs.in_library")}
                          </span>
                        </Show>
                        <Show when={!r().in_library && r().work?.open_access}>
                          <span class="chip">{t("refs.free_copy")}</span>
                        </Show>
                        <Show when={busy() === entry().index}>
                          <span class="spinner" aria-hidden="true" />
                        </Show>
                      </span>
                    </button>
                    <Show when={link()} fallback={<IconButton icon="search" size="sm" label={t("refs.google_scholar_tip")} onClick={() => void openExternal(googleScholar(r().work?.title ?? entry().text))} />}>
                      {(u) => <IconButton icon="external-link" size="sm" label={t("refs.open_link")} onClick={() => void openExternal(u())} />}
                    </Show>
                  </div>
                  <Show when={open() === entry().index}>
                    <WorkView paper={props.paper.id} entry={r()} onOpenPaper={openPaper} onGoTo={(page, y) => props.onGoTo(page, y)} />
                  </Show>
                </li>
              );
            }}
          </Index>
        </ul>
      </Show>
    </div>
  );
}
