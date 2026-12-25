// Scholarly sources that a suite makes up (`EP_SCHOLAR_REPLAY`): nothing reaches the network.

import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** Write answers `{ url, status?, body?, ms?, retry_after? }` into `dir`; a `url` that ends in `*`
 * stands for every address that begins so, the longest counts. */
export function replayOf(dir, answers) {
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  answers.forEach((a, n) => writeFileSync(join(dir, `${n}.json`), JSON.stringify({ status: 200, body: "", ...a })));
  return dir;
}

/** A work as OpenAlex answers it. */
export const openAlexWork = (n, title) => ({
  id: `https://openalex.org/W${9_000_000 + n}`,
  doi: `https://doi.org/10.5555/made.${n}`,
  title,
  publication_year: 2000 + (n % 20),
  authorships: [{ author: { display_name: `Author ${n}` } }],
  cited_by_count: 10 + n,
});
