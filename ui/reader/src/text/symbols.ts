// Symbols inside a plain sentence (the Explain card): models are asked for plain text and write
// "h_i"; the reader sees the symbol as the paper prints it. Pure: it only says which parts of the
// text are drawn, so it is tested without the app.

import { bare, looksLikeSymbol } from "../intel/symbol-hover.ts";
import { formulaEnd } from "./formula.ts";

/** A symbol of an equation: its LaTeX (or the characters printed) and its plain form. */
export interface Named {
  symbol: string;
  shown: string;
}

export interface Run {
  text: string;
  /** Drawn from this; `text` stands there until it is, or when it cannot be. */
  latex?: string;
}

/** What a symbol is drawn from; none for characters taken from the page that are no LaTeX. */
export function latexOf(s: Named): string | null {
  return /[\\{_^]/.test(s.symbol) || /^\p{L}$/u.test(s.symbol) ? s.symbol : null;
}

// One letter with something below or above it, as it is typed: "h_i", "T_{in}", "x^2".
const TYPED = /^(\p{L}\p{M}?)(?:_(?:\{([\p{L}\p{N},∞]{1,10})\}|([\p{L}\p{N},∞]{1,10})))?(?:\^(?:\{([\p{L}\p{N}+*-]{1,4})\}|(\p{N}{1,2}|[*])))?$/u;

function typed(word: string): string | null {
  const m = TYPED.exec(word);
  if (!m) return null;
  const below = m[2] ?? m[3];
  const above = m[4] ?? m[5];
  if (!below && !above) return null;
  // A mark over the letter is left to the paper's own symbols: they know its LaTeX.
  if (/\p{M}/u.test(m[1] ?? "")) return null;
  return `${m[1]}${below ? `_{${below}}` : ""}${above ? `^{${above}}` : ""}`;
}

// A word of the text with what belongs to a symbol in it; "h-index" and "d'accord" are one word.
const WORD = /[\p{L}\p{N}\p{M}∞](?:[\p{L}\p{N}\p{M}∞_^′*]|\{[^{}\s]{1,12}\}|[-'’](?=\p{L})|,(?=\p{L}\p{M}?(?![\p{L}\p{N}])))*/gu;

/** The text in parts: its words, and the symbols and formulas to draw. */
export function symbolRuns(text: string, symbols: readonly Named[]): Run[] {
  const known = new Map<string, string>();
  for (const s of symbols) {
    const latex = latexOf(s);
    const name = s.shown.normalize("NFC");
    if (latex && !known.has(name)) known.set(name, latex);
  }
  const out: Run[] = [];
  const words = (part: string): void => {
    let last = 0;
    for (const m of part.matchAll(WORD)) {
      // A comma belongs to a symbol only below it ("a_i,j"); else it ends the word.
      const word = m[0].includes("_") ? m[0] : (m[0].split(",")[0] ?? "");
      const name = bare(word).normalize("NFC");
      const latex = known.get(name);
      const drawn = latex && looksLikeSymbol(name) ? latex : typed(word);
      if (!drawn) continue;
      if (m.index > last) out.push({ text: part.slice(last, m.index) });
      out.push({ text: word, latex: drawn });
      last = m.index + word.length;
    }
    if (last < part.length) out.push({ text: part.slice(last) });
  };
  let from = 0;
  for (let i = 0; i < text.length; i++) {
    const end = formulaEnd(text, i);
    if (end < 0) continue;
    if (i > from) words(text.slice(from, i));
    const formula = text.slice(i, end);
    out.push({ text: formula, latex: formula.replace(/^\$+|\$+$/g, "").trim() });
    from = end;
    i = end - 1;
  }
  if (from < text.length) words(text.slice(from));
  return out;
}
