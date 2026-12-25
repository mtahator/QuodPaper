// "From the web" (P1.M2.SH.7, design §17.22): one field for a web address or a DOI. The dialog
// stays until the paper is here, so what goes wrong is said beside what was typed, with the way on:
// the paper's page in the browser, or allowing the sources a DOI needs.

import type { Paper } from "@quodpaper/bindings";
import { Button, Dialog, t } from "@quodpaper/kit";
import { type JSX, Match, Show, Switch, createSignal, onCleanup } from "solid-js";

import { bus, downloadPdf, openExternal } from "../host";
import { importPdf } from "../library";
import { byline, fetchCopy, network, setNetwork, whole } from "../references/state";
import { type Why, given, whyOf } from "./from-web";

type Step = "finding" | "downloading";
interface Failed {
  why: string;
  /** Where the person can go on in the browser. */
  page: string | null;
}

export function FromWeb(props: { onClose: () => void; onPaper: (p: Paper) => void }): JSX.Element {
  let input!: HTMLInputElement;
  let left = false;
  onCleanup(() => (left = true));
  const [step, setStep] = createSignal<Step | null>(null);
  const [paper, setPaper] = createSignal<{ title: string; by: string } | null>(null);
  const [failed, setFailed] = createSignal<Failed | null>(null);
  /** A DOI was given and the sources may not be asked yet. */
  const [asking, setAsking] = createSignal(false);

  const words = (e: unknown, otherwise?: Why): string => {
    const kind = whyOf(e);
    const why = kind === "source_failed" && otherwise ? otherwise : kind;
    return why ? t(`web.why.${why}`) : String((e as Error | null)?.message ?? e);
  };

  const byDoi = async (doi: string, pdf?: string): Promise<Paper | null> => {
    let page = `https://doi.org/${doi}`;
    let known = false;
    try {
      setStep("finding");
      const found = await bus("knowledge.find_work", { doi });
      if (left) return null;
      if (found.in_library) return await bus("workspace.get_paper", { id: found.in_library });
      const work = whole(found.work);
      known = true;
      page = work.links.doi ?? work.links.page ?? page;
      setPaper({ title: work.title, by: byline(work) });
      setStep("downloading");
      return await bus("workspace.get_paper", { id: await fetchCopy(work) });
    } catch (e) {
      // Its free PDF is known: a source that does not answer is no reason to come back with nothing.
      if (pdf && !left) return byAddress(pdf);
      setFailed({ why: words(e, known ? "copy_failed" : undefined), page: whyOf(e) === "unknown_work" ? null : page });
      return null;
    }
  };

  const byAddress = async (url: string): Promise<Paper | null> => {
    try {
      setStep("downloading");
      const file = await downloadPdf(url);
      return left ? null : await importPdf(file, url);
    } catch (e) {
      const why = whyOf(e);
      const nowhere = why === "bad_address" || why === "air_gapped";
      setFailed({ why: words(e), page: nowhere ? null : url });
      return null;
    }
  };

  const go = async (): Promise<void> => {
    const text = input.value.trim();
    if (!text || step()) return;
    setFailed(null);
    setPaper(null);
    const what = given(text);
    const direct = "doi" in what && !network().allowed && what.arxiv?.address ? what.arxiv.pdf : null;
    if ("doi" in what && !network().allowed && !direct) {
      // Air-gapped is the person's own choice for the whole app: it is not turned off from here.
      if (network().air_gapped) setFailed({ why: t("web.why.air_gapped"), page: null });
      else setAsking(true);
      return;
    }
    setAsking(false);
    const got = await (direct ? byAddress(direct) : "doi" in what ? byDoi(what.doi, what.arxiv?.pdf) : byAddress(what.url));
    setStep(null);
    if (got && !left) props.onPaper(got);
  };
  const allow = async (): Promise<void> => {
    setAsking(false);
    setStep("finding");
    try {
      await setNetwork({ allowed: true });
    } catch (e) {
      setFailed({ why: words(e), page: null });
      return;
    } finally {
      setStep(null);
    }
    if (!left) await go();
  };

  return (
    <Dialog
      title={t("web.title")}
      onCancel={props.onClose}
      actions={
        <>
          <Button onClick={props.onClose}>{t("common.cancel")}</Button>
          <Button variant="primary" icon="file-down" disabled={step() !== null} onClick={() => void (asking() ? allow() : go())}>
            {asking() ? t("web.allow") : t("web.download")}
          </Button>
        </>
      }
    >
      <input
        class="ep-input prompt-input"
        aria-label={t("web.field")}
        placeholder={t("web.placeholder")}
        ref={input}
        data-autofocus
        spellcheck={false}
        readOnly={step() !== null}
        onInput={() => {
          setAsking(false);
          setFailed(null);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") void go();
        }}
      />
      <div class="from-web" role="status">
        <Show when={paper()}>
          {(p) => (
            <p class="small">
              {p().title}
              <Show when={p().by}>
                <span class="muted"> · {p().by}</span>
              </Show>
            </p>
          )}
        </Show>
        <Switch fallback={<p class="muted small">{t("web.note")}</p>}>
          <Match when={step()}>
            {(s) => (
              <p class="muted small row">
                <span class="spinner" aria-hidden="true" />
                {t(s() === "finding" ? "web.finding" : "web.downloading")}
              </p>
            )}
          </Match>
          <Match when={asking()}>
            <p class="small">{t("web.ask")}</p>
          </Match>
          <Match when={failed()}>
            {(f) => (
              <>
                <p class="small">{f().why}</p>
                <Show when={f().page}>
                  {(page) => (
                    <Button variant="quiet" icon="external-link" onClick={() => void openExternal(page())}>
                      {t("web.open_page")}
                    </Button>
                  )}
                </Show>
              </>
            )}
          </Match>
        </Switch>
      </div>
    </Dialog>
  );
}
