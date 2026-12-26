// When the app looks for a new version, when it says so, and what it shows of the notes
// (docs/design/updates-2026-12-26.md). Only decisions: no window, no clock, no storage.

export const DAY = 24 * 60 * 60 * 1000;
/** How long *Later* is kept for one version. */
export const LATER = 7 * DAY;

/** A newer version, as the host tells it (`update_check`). */
export interface Update {
  version: string;
  notes: string;
  page: string;
  size: number;
  installs: boolean;
}

/** A version the person put off, until when. */
export interface Later {
  version: string;
  until: number;
}

export const isLater = (v: unknown): v is Later | null =>
  v === null || (typeof v === "object" && typeof (v as Later).version === "string" && typeof (v as Later).until === "number");

/** Whether to look now: at most once a day. A last look in the future is a clock that was changed. */
export const due = (last: number, now: number): boolean => now - last >= DAY || last > now;

/** Whether a version that was found is said without being asked: not while it is put off. */
export const tells = (version: string, later: Later | null, now: number): boolean => later?.version !== version || now >= later.until || later.until > now + LATER;

/** The part of the release notes about what changed: not how to download and install. */
export const changes = (notes: string): string => (notes.split(/^##+ +(?:Downloads?|Install\w*)\b.*$/im)[0] ?? "").trim();

/** The notes of this version among the files of `docs/releases` (`…/v0.2.1-alpha.md`). */
export function notesOf(version: string, files: Record<string, string>): string {
  const own = Object.keys(files).find((f) => new RegExp(`/v${version.replaceAll(".", "\\.")}(-[\\w.]+)?\\.md$`).test(f));
  return own ? changes(files[own] ?? "") : "";
}

export type Problem = "air_gapped" | "reach" | "busy" | "not_signed" | "place" | "other";

/** Why it did not work, from the host's word for it. */
export function problemOf(kind: string | undefined): Problem {
  if (kind === "air_gapped" || kind === "not_signed") return kind;
  if (kind === "not_installed") return "place";
  if (kind === "no_answer") return "reach";
  return kind === "refused" ? "busy" : "other";
}
