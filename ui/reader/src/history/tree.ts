// The history of a paper's annotations as a tree (design history-2026-12-14). Pure: the line of
// steps the panel shows, where it branches, and the other branches' ends.

/** What the panel needs of a step (the bindings' `HistoryStep`). */
export interface Step {
  step: number;
  parent: number;
  at_ms: number;
}

/** What the panel needs of the history (the bindings' `AnnotationHistory`). */
export interface Tree<S extends Step = Step> {
  head: number;
  redo?: number | null;
  steps: S[];
}

/** A row of the panel: step 0 is the paper as first opened. */
export interface Row<S extends Step = Step> {
  step: number;
  of: S | null;
  /** done: up to the state; current: the state; after: undone, Redo goes there. */
  state: "done" | "current" | "after";
  /** Other branches that start from this step. */
  branches: number;
}

function children<S extends Step>(t: Tree<S>): Map<number, number[]> {
  const m = new Map<number, number[]>();
  for (const s of t.steps) m.set(s.parent, [...(m.get(s.parent) ?? []), s.step]);
  return m;
}

const newest = (list: number[] | undefined): number | undefined => (list && list.length ? Math.max(...list) : undefined);

/** The steps shown, oldest first: from the paper as opened, through the state, on along Redo
 *  (from the state, the step Redo goes to; after it, the newest child) to the end of its branch. */
export function lineOf<S extends Step>(t: Tree<S>): number[] {
  const parent = new Map(t.steps.map((s) => [s.step, s.parent]));
  const up: number[] = [];
  for (let at: number | undefined = t.head; at !== undefined && up.length <= t.steps.length; at = at === 0 ? undefined : (parent.get(at) ?? 0)) up.push(at);
  const line = up.reverse();
  const kids = children(t);
  let next = t.redo ?? newest(kids.get(t.head));
  while (next !== undefined && !line.includes(next)) {
    line.push(next);
    next = newest(kids.get(next));
  }
  return line;
}

/** The rows of the panel. */
export function rowsOf<S extends Step>(t: Tree<S>): Row<S>[] {
  const line = lineOf(t);
  const byStep = new Map(t.steps.map((s) => [s.step, s]));
  const kids = children(t);
  const at = line.indexOf(t.head);
  return line.map((step, i) => ({
    step,
    of: byStep.get(step) ?? null,
    state: i < at ? "done" : i === at ? "current" : "after",
    branches: (kids.get(step) ?? []).filter((k) => !line.includes(k)).length,
  }));
}

/** The other branches from a step of the line: for each, its end (newest child on), its last step
 *  and how many steps it has. Newest first. */
export function branchesAt<S extends Step>(t: Tree<S>, step: number): { tip: number; last: S; steps: number }[] {
  const line = lineOf(t);
  const kids = children(t);
  const byStep = new Map(t.steps.map((s) => [s.step, s]));
  return (kids.get(step) ?? [])
    .filter((k) => !line.includes(k))
    .map((first) => {
      let tip = first;
      let steps = 1;
      for (let n = newest(kids.get(tip)); n !== undefined; n = newest(kids.get(tip))) {
        tip = n;
        steps++;
      }
      return { tip, last: byStep.get(tip) as S, steps };
    })
    .sort((a, b) => b.last.at_ms - a.last.at_ms);
}
