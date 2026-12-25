// What `perf.mjs` holds a measurement to. Only budgets the project has written down and measured:
// no long task over 100 ms while scrolling (ADR-003, amendment 1; P1.M2.VW), less than 150 MB for
// a paper of about 30 pages (P1.M2.VW; reader-parity `acc.memory`), the first page within 1 s
// (design language §17.3), and under 5 % of the frames of a fast scroll over 50 ms
// (docs/design/app-fix-plan-2026-12-25.md, 24). Blank pages during a flick are reported, not judged.

export const BUDGETS = { first_page_ms: 1000, longest_task_ms: 100, memory_mb: 150, memory_up_to_pages: 35, slow_frames_pct: 5 };

const number = (v) => typeof v === "number" && Number.isFinite(v);

/** The verdicts for one paper's measurement. A measurement that failed or lacks a value fails
 * every budget: what was not measured is not known to be within it. */
export function judgePerf(r) {
  const measured =
    !!r && !r.error &&
    ["pages", "scroll_steps", "first_page_ms", "longest_task_ms", "canvas_mb", "js_heap_mb", "flick_over_50ms_pct"].every((k) => number(r[k])) &&
    r.pages > 0 && (r.pages === 1 || r.scroll_steps > 0) && r.drawn_by !== "nothing";
  const memory = measured ? r.js_heap_mb + r.canvas_mb : null;
  return {
    measured,
    first_page: measured && r.first_page_ms < BUDGETS.first_page_ms,
    long_tasks: measured && r.longest_task_ms <= BUDGETS.longest_task_ms,
    frames: measured && r.flick_over_50ms_pct < BUDGETS.slow_frames_pct,
    // The budget is for a paper of that size; a longer one is reported only.
    memory: measured && (r.pages > BUDGETS.memory_up_to_pages || memory < BUDGETS.memory_mb),
    memory_mb: memory,
  };
}

/** What `speed.mjs` holds the steps of a person to, in ms (docs/design/app-fix-plan-2026-12-25.md, §4). */
export const SPEED = {
  start: 1500,
  library_clicks: 80,
  connected_panel: 300,
  connected_panel_again: 100,
  layout_change: 500,
  map_first: 1000,
  map_made_anew: 1000,
  kept_map: 200,
  map_150_first: 10_000,
  matrix_again: 200,
  discover_first_work: 5000,
  discover: 60_000,
};

/** Within its budget; what was not measured is not. */
export const judgeSpeed = (name, ms) => number(ms) && number(SPEED[name]) && ms <= SPEED[name];

/** The middle of some measurements; `null` when one of them is missing. */
export const middle = (all) => (all.length > 0 && all.every(number) ? [...all].sort((a, b) => a - b)[Math.floor(all.length / 2)] : null);

/** What `scroll.mjs` holds a scroll to: times in ms, and the share of frames that may come late. */
export const SCROLL = { longest_task_ms: 100, sharp_ms: 500, words_ms: 800, again_ms: 100, late_share: 0.1 };
