// The AI outline and Quick Read (P1.M7.UND.4–5, UI.3). Pure: where a quoted point is, and when a
// search reads as a question.

interface Quad {
  page: number;
  p: { x: number; y: number }[];
}

/** The top of a point's passage on its page (points), for going there. */
export function topOf(quads: readonly Quad[], page: number): number {
  const ys = quads.filter((q) => q.page === page).flatMap((q) => q.p.map((x) => x.y));
  return ys.length ? Math.min(...ys) : 0;
}

/** Whether what was typed asks something (Quick Read is offered): a question mark, a question
 *  word first, or four words or more. */
export function asksSomething(text: string): boolean {
  const q = text.trim();
  if (!q) return false;
  if (q.endsWith("?")) return true;
  const words = q.split(/\s+/);
  return /^(what|why|how|which|who|whom|whose|when|where|does|do|did|is|are|was|were|can|could|should|would|will)$/i.test(words[0] ?? "") || words.length >= 4;
}
