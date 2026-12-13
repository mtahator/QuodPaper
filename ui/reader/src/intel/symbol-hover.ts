// Symbols the paper defines, shown on hover (plan 2026-12-12 C5): a word of the page that is one
// of the paper's symbols ("where ρ is the density", a Nomenclature list) opens a small card with
// its meaning. Pure, so the matching is tested without the app.

export interface DefinedSymbol {
  printed: string;
  meaning: string;
  page: number;
}

/** Hover delay for every preview on the page, in milliseconds. */
export const HOVER_MS = 300;

// Single letters that are words, not symbols, in running text.
const WORDS = new Set(["a", "A", "I", "O"]);

/** The word as a symbol: without the punctuation around it ("ρ," → "ρ", "(T_in)" → "T_in"). */
export function bare(word: string): string {
  return word
    .trim()
    .replace(/^[([{"'“‘]+/u, "")
    .replace(/[)\]}"'”’.,;:!?]+$/u, "");
}

/** Whether a word can be a symbol at all: short, and not a plain word of several small letters. */
export function looksLikeSymbol(word: string): boolean {
  const w = bare(word);
  if (!w || w.length > 12 || WORDS.has(w)) return false;
  // "density" is a word; "Re", "Nu", "T_in", "ρ", "x2", "ΔT" are symbols.
  return !/^\p{Ll}{3,}$/u.test(w);
}

/** The paper's symbol a word stands for, by its printed form; `null` when it is none. */
export function symbolFor<S extends DefinedSymbol>(symbols: readonly S[], word: string): S | null {
  if (!looksLikeSymbol(word)) return null;
  const w = bare(word);
  return symbols.find((s) => bare(s.printed) === w) ?? null;
}
