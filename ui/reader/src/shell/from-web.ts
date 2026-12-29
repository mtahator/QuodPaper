// What the person gave to download: a DOI or a web address; and which words tell why nothing came
// of it. Free of the host, so it is tested alone.

export type Given = { doi: string; arxiv?: Arxiv } | { url: string };
/** An arXiv paper: its DOI brings authors and year, and its PDF is free. */
export interface Arxiv {
  pdf: string;
  /** Its web address was given: the PDF may be downloaded without asking the sources. */
  address: boolean;
}

const DOI = /^(?:doi:?\s*)?(10\.\d[\d.]*\/\S+)$/i;
const RESOLVER = /^(?:https?:\/\/)?(?:dx\.|www\.)?doi\.org\/(.+)$/i;

/** `1706.03762`, or as it was until 2007 `hep-th/9901001`; a version may follow. */
const ARXIV = /^(\d{2}(?:0[1-9]|1[0-2])\.\d{4,5}|[a-z]+(?:-[a-z]+)?(?:\.[a-z]{2})?\/\d{7})(v\d+)?$/i;
const ARXIV_PAGE = /^(?:https?:\/\/)?(?:www\.|export\.)?arxiv\.org\/(?:abs|pdf|html)\/([^?#]+?)(?:\.pdf)?\/?(?:[?#].*)?$/i;

/** Copied from arXiv it can have its subject behind it: `arXiv:1706.03762v5 [cs.CL]`, also with the date. */
const SUBJECT = /\s*\[[a-z-]+(?:\.[a-z-]+)?\](?:\s+\d{1,2} [a-z]{3} \d{4})?$/i;

function arxiv(text: string): Given | null {
  const page = ARXIV_PAGE.exec(text)?.[1];
  const [, id, version] = ARXIV.exec(page ?? text.replace(/^arxiv:\s*/i, "").replace(SUBJECT, "")) ?? [];
  return id ? { doi: `10.48550/arXiv.${id}`, arxiv: { pdf: `https://arxiv.org/pdf/${id}${version ?? ""}`, address: page !== undefined } } : null;
}

/** Read the field. An address written without `https://` gets it. */
export function given(text: string): Given {
  const t = text.trim();
  const link = RESOLVER.exec(t)?.[1];
  const doi = DOI.exec(link ? decoded(link) : t)?.[1];
  if (doi) return { doi };
  const paper = arxiv(t);
  if (paper) return paper;
  // A number is no address: it is refused, not looked for.
  return { url: /^[\w-]+(\.[\w-]+)+(\/|$)/.test(t) && !/^[\d.]+$/.test(t) ? `https://${t}` : t };
}

/** The DOI a publisher's address holds (`…/doi/pdf/10.1000/abc.1?download=true`): when the site does
 * not give the PDF, a free copy elsewhere can be looked for. */
export function doiIn(url: string): string | null {
  const doi = /(?:^|[/=])(10\.\d{4,9}\/[^\s?#&]+)/.exec(decoded(url))?.[1];
  return doi?.replace(/(?:\/(?:full|pdf|epdf|abstract|html|fulltext))+$/i, "").replace(/(?:\.full)?(?:\.pdf)?\/?$/i, "") || null;
}

function decoded(link: string): string {
  try {
    return decodeURIComponent(link);
  } catch {
    return link;
  }
}

/** Kinds of failure the window has words for: `web.why.<kind>`. */
const KINDS = ["bad_address", "not_pdf", "refused", "missing", "no_answer", "too_large", "unknown_work", "not_open_access", "source_failed", "sources_wait", "network_off", "copy_refused", "copy_missing", "copy_no_answer", "copy_no_pdf", "air_gapped"] as const;
export type Why = (typeof KINDS)[number];

/** The kind of a failure of the host (`{ kind, message }`) or of an engine; null for any other. */
export function whyOf(e: unknown): Why | null {
  const x = e as { kind?: string; error?: { kind?: string } } | null;
  const kind = x?.error?.kind ?? x?.kind;
  return KINDS.find((k) => k === kind) ?? null;
}
