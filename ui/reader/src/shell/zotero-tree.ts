// Zotero's collections as a tree for the import sheet (plan C2). Pure, so it is tested alone.

import type { ZoteroCollection } from "@electropaper/bindings";

/** Collections in tree order with their depth. */
export function tree(collections: ZoteroCollection[]): { c: ZoteroCollection; depth: number }[] {
  const keys = new Set(collections.map((c) => c.key));
  const out: { c: ZoteroCollection; depth: number }[] = [];
  const walk = (parent: string | null, depth: number): void => {
    for (const c of collections.filter((x) => (x.parent && keys.has(x.parent) ? x.parent : null) === parent).sort((a, b) => a.name.localeCompare(b.name))) {
      out.push({ c, depth });
      walk(c.key, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}
