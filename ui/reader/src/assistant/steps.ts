// What the chat says it is doing while it answers (design §17.14, docs/design/table-rows-2026-12-22.md):
// a list that grows, the last line being what is done now.

/** Where an answer is (event `knowledge.chatting`). */
export type ChatStep = "planning" | "reading" | "searching" | "finding" | "web" | "answering" | "checking" | "done";

/** An event of an answer: its step, and what is being done, in words. */
export interface StepEvent {
  step: ChatStep;
  detail?: string | null;
}

/** The list after one more event; `before` is the step of the event before it, `plain` the words
 * for a step nobody described. */
export function addStep(steps: readonly string[], before: ChatStep, { step, detail }: StepEvent, plain: (step: ChatStep) => string): readonly string[] {
  // Without words: more of the step already shown (the answer growing), or nothing new to say.
  if (!detail && steps.length > 0 && (step === before || step === "planning" || step === "done")) return steps;
  const line = detail || plain(step);
  // Two tools may look at the same table: it is said once.
  return steps.includes(line) ? steps : [...steps, line];
}
