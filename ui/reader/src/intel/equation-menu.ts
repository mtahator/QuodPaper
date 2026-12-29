// The menu of an equation: the same in Contents and on the page.

import type { KnownEquation } from "@quodpaper/bindings";
import { type MenuItem, t } from "@quodpaper/kit";

import { looker } from "./enhance";
import { canEnhance } from "./enhance-plan";
import { modelReady } from "./state";

export interface EquationActions {
  /** Its card beside it; `edit`: with its LaTeX to be typed. */
  show: (edit: boolean) => void;
  copy: () => void;
  enhance: () => void;
}

/** `known`: what the list of the paper says of it; none when it is not listed. */
export function equationMenu(known: KnownEquation | undefined, does: EquationActions): MenuItem[] {
  return [
    { label: t("equation.compare"), icon: "eye", run: () => does.show(false) },
    { label: t("equation.edit"), icon: "pencil", run: () => does.show(true) },
    ...(known?.latex || modelReady("latex-ocr") ? [{ label: t("intel.copy_latex"), icon: "sigma" as const, run: does.copy }] : []),
    ...(looker() && (!known || canEnhance(known)) ? [{ label: t("enhance.one"), icon: "sparkles" as const, run: does.enhance }] : []),
  ];
}
