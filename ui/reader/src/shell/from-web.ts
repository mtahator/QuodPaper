// What the person gave to download: a DOI or a web address; and which words tell why nothing came
// of it. Free of the host, so it is tested alone.

export type Given = { doi: string } | { url: string };

const DOI = /^(?:doi:?\s*)?(10\.\d[\d.]*\/\S+)$/i;
const RESOLVER = /^(?:https?:\/\/)?(?:dx\.|www\.)?doi\.org\/(.+)$/i;

/** Read the field. An address written without `https://` gets it. */
export function given(text: string): Given {
  const t = text.trim();
  const link = RESOLVER.exec(t)?.[1];
  const doi = DOI.exec(link ? decoded(link) : t)?.[1];
  if (doi) return { doi };
  return { url: /^[\w-]+(\.[\w-]+)+(\/|$)/.test(t) ? `https://${t}` : t };
}

function decoded(link: string): string {
  try {
    return decodeURIComponent(link);
  } catch {
    return link;
  }
}

/** Kinds of failure the window has words for: `web.why.<kind>`. */
const KINDS = ["bad_address", "not_pdf", "refused", "missing", "no_answer", "too_large", "unknown_work", "not_open_access", "source_failed", "network_off", "copy_failed", "air_gapped"] as const;
export type Why = (typeof KINDS)[number];

/** The kind of a failure of the host (`{ kind, message }`) or of an engine; null for any other. */
export function whyOf(e: unknown): Why | null {
  const x = e as { kind?: string; error?: { kind?: string } } | null;
  const kind = x?.error?.kind ?? x?.kind;
  return KINDS.find((k) => k === kind) ?? null;
}
