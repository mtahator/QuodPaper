// Citing (plan C1): pure helpers of the Cite sheet. The citations themselves are made by the
// Publishing engine (`publishing.cite`, `publishing.export`).

import type { Format, Item, Style } from "@electropaper/bindings";

export const STYLES: Style[] = ["apa", "ieee", "chicago", "acs", "vancouver", "harvard", "mla"];
export const FORMATS: Format[] = ["bibtex", "ris", "csl_json", "endnote_xml"];

/** A run of an entry's text, italic or bold as the style asks. */
export interface Run {
  text: string;
  italic: boolean;
  bold: boolean;
}

const ENTITIES: Record<string, string> = { "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": '"' };

/** The runs of an entry's HTML (only `<i>` and `<b>`; the rest is escaped text), never parsed as a page. */
export function runs(html: string): Run[] {
  const out: Run[] = [];
  let italic = false;
  let bold = false;
  for (const part of html.split(/(<\/?[ib]>)/)) {
    if (part === "<i>") italic = true;
    else if (part === "</i>") italic = false;
    else if (part === "<b>") bold = true;
    else if (part === "</b>") bold = false;
    else if (part) out.push({ text: part.replace(/&(amp|lt|gt|quot);/g, (m) => ENTITIES[m] ?? m), italic, bold });
  }
  return out;
}

/** What the Reader knows about a reference that was matched to a work: the work's fields, the entry as printed. */
export function itemOfWork(work: { title: string; authors: string[]; venue?: string | null; year?: number | null; ids: { doi?: string | null }; links: { page?: string | null } }, printed: string): Item {
  return {
    kind: "article",
    title: work.title,
    authors: work.authors,
    year: work.year != null ? String(work.year) : null,
    container: work.venue ?? null,
    volume: null,
    issue: null,
    pages: null,
    publisher: null,
    doi: work.ids.doi ?? null,
    url: work.ids.doi ? null : (work.links.page ?? null),
    text: printed,
  };
}

/** A file name for saving: the title's first words, then the format's extension. */
export function fileName(title: string, extension: string): string {
  const words = title
    .replace(/[\\/:*?"<>|]+/g, " ")
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 6)
    .join("-");
  return `${words || "references"}.${extension}`;
}
