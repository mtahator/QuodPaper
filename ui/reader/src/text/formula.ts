// The one grammar of a formula written between dollars, read by answers and by the notebook alike
// (`syntax.ts`, `notes/writing.ts`), so both draw the same formulas.

/** Where the formula that opens at `at` ends (just after its closing dollars), or -1.
 *
 *  `$…$` and `$$…$$`: the opening is not escaped; `\$` is a dollar sign. A single opening is not
 *  followed by a space, its closing is not after one and not before a digit or another dollar;
 *  `$$ x $$`, as models write it, is fine. Prices stay words: "$5 and $6", "$5-$10"; a formula that starts with a digit and holds
 *  words but no sign of math ("$2 billion (in 2015 US$") is words too. */
export function formulaEnd(text: string, at: number): number {
  if (text[at] !== "$" || text[at - 1] === "\\" || text[at - 1] === "$") return -1;
  const display = text[at + 1] === "$";
  const open = at + (display ? 2 : 1);
  const first = text[open];
  if (first === undefined || first === "$" || (!display && /\s/.test(first))) return -1;
  for (let i = open; i < text.length; i++) {
    if (text[i] === "\\") {
      i++;
      continue;
    }
    if (text[i] !== "$" || (display && text[i + 1] !== "$")) continue;
    if (display) return text.slice(open, i).trim() === "" ? -1 : i + 2;
    if (/\s/.test(text[i - 1] ?? "")) return -1;
    if (/[\d$]/.test(text[i + 1] ?? "")) return -1;
    const body = text.slice(open, i);
    return /^\d/.test(body) && /\s/.test(body) && !/[\\^_=+<>{]/.test(body) ? -1 : i + 1;
  }
  return -1;
}
