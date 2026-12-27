// A copy that says how it went. Free of the page, so it is tested alone.

/** Run a copy and say that it worked, or that it did not; true when it did. Call it in the click itself. */
export async function copySays(write: () => Promise<unknown>, words: { done: string | (() => string); failed: string }, say: (text: string) => void): Promise<boolean> {
  try {
    await write();
  } catch {
    // Also a page without a clipboard: `write` throws before it promises anything.
    say(words.failed);
    return false;
  }
  say(typeof words.done === "string" ? words.done : words.done());
  return true;
}
