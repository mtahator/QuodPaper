/** One chip per page (of each paper), in the order of the papers and their pages; the first of
 *  several is the one kept. */
export function chipsByPage<T extends { page: number; paper?: string }>(items: readonly T[]): T[] {
  const seen = new Map<string, T>();
  for (const x of items) {
    const key = `${x.paper ?? ""}:${x.page}`;
    if (!seen.has(key)) seen.set(key, x);
  }
  return [...seen.values()].sort((a, b) => (a.paper ?? "").localeCompare(b.paper ?? "") || a.page - b.page);
}
