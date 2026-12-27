// A copy that says how it went. Free of the page, so it is tested alone.

/** What is said, with a button when there is more to do. */
export interface Says {
  text: string;
  action?: { label: string; run: () => void };
  ms?: number;
}

/** Run a copy and say that it worked, or that it did not; true when it did. Call it in the click itself. */
export async function copySays(write: () => Promise<unknown>, words: { done: string | (() => Says); failed: string }, say: (text: string, action?: Says["action"], ms?: number) => void): Promise<boolean> {
  try {
    await write();
  } catch {
    // Also a page without a clipboard: `write` throws before it promises anything.
    say(words.failed);
    return false;
  }
  const { text, action, ms } = typeof words.done === "string" ? ({ text: words.done } as Says) : words.done();
  say(text, action, ms);
  return true;
}
