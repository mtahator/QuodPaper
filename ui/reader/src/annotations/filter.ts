// Which marks a filter lets through: the paper's list (the Annotations tab) and the library's
// (the Highlights view) ask the same way. Pure.

export interface Filterable {
  paper?: string;
  page?: number;
  color: string;
  category?: string | null;
  author?: string | null;
  text?: string | null;
  body?: string | null;
}

export interface Filter {
  paper?: string | null;
  page?: number | null;
  colors?: readonly string[];
  category?: string | null;
  author?: string | null;
  /** Each must be found in the quoted text, the comment or `more`; case is not looked at. */
  words?: readonly string[];
}

/** `more` is what else is searched for the words (replies, the paper's title). */
export function passes(m: Filterable, f: Filter, more: readonly string[] = []): boolean {
  if (f.paper && m.paper !== f.paper) return false;
  if (f.page && m.page !== f.page) return false;
  if (f.colors?.length && !f.colors.some((c) => c.toLowerCase() === m.color.toLowerCase())) return false;
  if (f.category && m.category !== f.category) return false;
  if (f.author && m.author !== f.author) return false;
  if (!f.words?.length) return true;
  const hay = [m.text ?? "", m.body ?? "", ...more].join("\n").toLowerCase();
  return f.words.every((w) => hay.includes(w.toLowerCase()));
}
