// Copying the LaTeX of an equation: from the menu of the page and from its card, with one message.

import type { BlobRef, DocObject, Equation } from "@quodpaper/bindings";
import { copyTextLater, showToast, t } from "@quodpaper/kit";

import { equationsNow } from "../assistant/explain";
import { bus } from "../host";
import { openSettings } from "../shell/settings-page";
import { copyText, copying } from "../text/copy";
import { type After, saysAfterCopy, saysAfterEnhance } from "./copy-latex-says";
import { endOf, enhance, hasAgreed, looker, looksWell } from "./enhance";
import { setPeek } from "./state";

/** These messages are longer than "Copied", and hold a button. */
const STAYS = 10_000;

export interface Place {
  paper: string;
  file: BlobRef;
  object: DocObject;
  /** Where the equation is on screen: its card opens there. */
  at: DOMRect;
}

const read = (p: Place): Promise<Equation> => bus("document.equation", { file: p.file, object: { page: p.object.rect.page, id: p.object.id } });

/** Copy at once (`known`: what the card shows), then say what is known of it. */
export function copyLatex(p: Place, known?: Equation): void {
  let e = known;
  const latex = async (): Promise<string> => {
    e ??= await read(p);
    if (!e.latex) throw new Error("no LaTeX");
    return e.latex;
  };
  copying(
    () => copyTextLater(latex()),
    () => {
      const got = e as Equation;
      const said = saysAfterCopy(got, equationsNow());
      const run: Record<After, () => void> = {
        enhance: () => void enhanceCopied(p, got.latex ?? ""),
        connect: () => openSettings("llm"),
        choose: () => openSettings("llm"),
      };
      return { text: t(said.key, said.args), ...(said.button ? { action: { label: t(`copied.button.${said.button}`), run: run[said.button] }, ms: STAYS } : {}) };
    },
  );
}

/** Enhance from the menu of the page: in the card, which asks, says how far it is, and shows both. */
export function enhanceInCard(p: Place): void {
  setPeek({ kind: "object", at: p.at, file: p.file, object: p.object, beside: true });
  // A model that may not be good enough: the card says so first, and has the button.
  if (looksWell()) void enhance(p.paper, p.file, [{ object: p.object.id, page: p.object.rect.page }], "card");
}

/** Enhance what was copied. The clipboard may hold something else by then, so it is never changed here. */
async function enhanceCopied(p: Place, copied: string): Promise<void> {
  const card = (): void => void setPeek({ kind: "object", at: p.at, file: p.file, object: p.object });
  // The first picture of a paper needs its yes: the card asks for it.
  if (hasAgreed(p.paper) && !looker()?.offered) showToast(t("copied.enhancing"));
  else card();
  const end = await enhance(p.paper, p.file, [{ object: p.object.id, page: p.object.rect.page }], "card");
  if (end === "failed") return showToast(endOf(p.file) ?? "");
  if (end !== "done") return;
  const e = await read(p).catch(() => null);
  if (!e) return;
  const said = saysAfterEnhance(copied, e);
  const button = said.button === "copy" ? { label: t("chat.copy"), run: () => copyText(e.latex ?? "", t("intel.copied_latex")) } : said.button === "compare" ? { label: t("enhance.pick_open"), run: card } : undefined;
  showToast(t(said.key, { model: e.looked_by ?? "" }), button, STAYS);
}
