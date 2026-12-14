// The AI outline (P1.M7.UND.4, UI.3). Pure: where a quoted point is.

interface Quad {
  page: number;
  p: { x: number; y: number }[];
}

/** The top of a point's passage on its page (points), for going there. */
export function topOf(quads: readonly Quad[], page: number): number {
  const ys = quads.filter((q) => q.page === page).flatMap((q) => q.p.map((x) => x.y));
  return ys.length ? Math.min(...ys) : 0;
}

