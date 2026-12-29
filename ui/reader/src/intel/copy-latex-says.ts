// What is said after LaTeX was copied (docs/design/plan-0.3.1.md, phase 4). Copying is never held
// up; an unproven reading is never said to be right. Free of the host, so it is tested alone.

import type { Equation } from "@quodpaper/bindings";
import type { MessageKey } from "@quodpaper/kit";

import type { EquationState } from "../shell/where-models";

export type After = "enhance" | "connect" | "choose";

export interface Said {
  key: MessageKey;
  args: Record<string, string>;
  /** The button of the message. */
  button: After | null;
}

export function saysAfterCopy(e: Pick<Equation, "check" | "looked_by" | "edited" | "confirmed" | "likely">, model: EquationState): Said {
  if (e.check === "sure" || e.confirmed || e.likely) return { key: "intel.copied_latex", args: {}, button: null };
  if (e.edited) return { key: "copied.edited", args: {}, button: null };
  if (e.looked_by) return { key: "copied.looked", args: { model: e.looked_by }, button: null };
  if (model.is === "none") return { key: "copied.no_model", args: {}, button: "connect" };
  if (model.is === "off") return { key: "copied.no_model", args: {}, button: null };
  if (model.is === "mistakes" || model.is === "slow") return { key: `copied.unfit.${model.is}`, args: {}, button: "choose" };
  return { key: "copied.not_proven", args: {}, button: "enhance" };
}

/** What a look at the copied equation brought; the clipboard is left as it is. */
export function saysAfterEnhance(copied: string, e: Pick<Equation, "check" | "latex" | "other" | "likely">): { key: MessageKey; button: "copy" | "compare" | null } {
  if (e.check === "sure") return e.latex === copied ? { key: "copied.proven_now", button: null } : { key: "copied.better", button: "copy" };
  if (e.likely) return e.latex === copied ? { key: "copied.likely_now", button: null } : { key: "copied.likely_better", button: "copy" };
  return e.other ? { key: "copied.changed", button: "compare" } : { key: "copied.still_not", button: null };
}
