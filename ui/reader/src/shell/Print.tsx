// Printing prints the paper, never the window (design language §17.9). The sheet asks which pages and
// whether to include the annotations; the system's print dialog then gets the PDF itself, with exactly
// those pages: nothing is drawn as a picture, so it is there at once, sharp, and with its text.

import type { Paper } from "@quodpaper/bindings";
import { Button, Dialog, t } from "@quodpaper/kit";
import { type JSX, Show, createSignal } from "solid-js";

import { annotationsOf } from "../annotations/state";
import { bus, printPdf } from "../host";

/** "1-5, 8, 11-13" → page numbers within 1..n, in order; null when it cannot be read. */
export function parseRange(text: string, n: number): number[] | null {
  const out = new Set<number>();
  for (const part of text.split(",").map((x) => x.trim()).filter(Boolean)) {
    const m = part.match(/^(\d+)(?:\s*[-–]\s*(\d+))?$/);
    if (!m) return null;
    const a = Number(m[1]);
    const b = m[2] ? Number(m[2]) : a;
    if (a < 1 || b < a || a > n) return null;
    for (let p = a; p <= Math.min(b, n); p++) out.add(p);
  }
  return out.size > 0 ? [...out].sort((x, y) => x - y) : null;
}

export function PrintSheet(props: { paper: Paper; pages: number; current: number; onClose: () => void }): JSX.Element {
  const hasMarks = (): boolean => (annotationsOf(props.paper.id)?.annotations.length ?? 0) > 0;
  const [which, setWhich] = createSignal<"all" | "current" | "range">("all");
  const [range, setRange] = createSignal("");
  const [withMarks, setWithMarks] = createSignal(hasMarks());
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  /** The pages to print; none stands for all of them. */
  const chosen = (): number[] | null => {
    if (which() === "all") return [];
    if (which() === "current") return [props.current];
    return parseRange(range(), props.pages);
  };

  const print = async (): Promise<void> => {
    const pages = chosen();
    if (!pages) {
      setError(t("print.bad_range", { n: props.pages }));
      return;
    }
    setError(null);
    setBusy(true);
    try {
      const copy = await bus("document.print_copy", { paper: props.paper.id, file: props.paper.file, pages, annotations: withMarks() || !hasMarks() });
      await printPdf(copy.hash, props.paper.title ?? t("print.title"));
      props.onClose();
    } catch (e) {
      setError(String((e as Error)?.message ?? e));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t("print.title")}
      onCancel={props.onClose}
      actions={
        <>
          <Button onClick={props.onClose}>{t("common.cancel")}</Button>
          <Button variant="primary" icon="printer" disabled={busy()} onClick={() => void print()}>
            {t("print.print")}
          </Button>
        </>
      }
    >
      <div class="print-sheet">
        <label class="check">
          <input type="radio" name="print-pages" checked={which() === "all"} onChange={() => setWhich("all")} />
          {t("print.all", { n: props.pages })}
        </label>
        <label class="check">
          <input type="radio" name="print-pages" checked={which() === "current"} onChange={() => setWhich("current")} />
          {t("print.current", { n: props.current })}
        </label>
        <label class="check print-range">
          <input type="radio" name="print-pages" checked={which() === "range"} onChange={() => setWhich("range")} />
          {t("print.range")}
          <input
            class="ep-input"
            placeholder="1-5, 8, 11-13"
            value={range()}
            onFocus={() => setWhich("range")}
            onInput={(e) => setRange(e.currentTarget.value)}
            aria-label={t("print.range")}
          />
        </label>
        <label class="check">
          <input type="checkbox" checked={withMarks()} disabled={!hasMarks()} onChange={(e) => setWithMarks(e.currentTarget.checked)} />
          {t("print.annotations")}
        </label>
        <Show when={error()}>
          <p class="error">{error()}</p>
        </Show>
      </div>
    </Dialog>
  );
}
