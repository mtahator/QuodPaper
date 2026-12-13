// The numbers a mention names, for the strip of its popover (plan 2026-12-12 A4b). Pure, so the
// unit tests run it without a window.

import type { MentionTarget } from "@electropaper/bindings";

/** "2B", "S3", "4". */
export function targetName(x: MentionTarget): string {
  return `${x.number}${x.panel ?? ""}`;
}

/** The next index after a step, going round at either end. */
export function stepIndex(index: number, by: number, count: number): number {
  if (count < 2) return 0;
  return (((index + by) % count) + count) % count;
}

/** Where the popover opens: the first thing that is in this paper, else the first one. */
export function firstShown(targets: MentionTarget[]): number {
  return Math.max(0, targets.findIndex((x) => !!x.object));
}

/** Whether a mention is worth an underline: something to show or something to say. */
export function worthShowing(targets: MentionTarget[] | undefined): boolean {
  return (targets ?? []).some((x) => !!x.object || !!x.missing);
}
