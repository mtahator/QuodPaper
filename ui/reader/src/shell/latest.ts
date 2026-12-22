/** Only the newest of the calls counts: `const current = start(); … if (!current()) return;`. */
export function latest(): () => () => boolean {
  let n = 0;
  return () => {
    const mine = ++n;
    return () => mine === n;
  };
}
