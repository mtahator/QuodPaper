// A setting shown before it has loaded, or never touched, is not written back (it would overwrite what
// the person chose). `chosen` is null until the switch is used. Pure.

/** What the switch shows: the person's choice, else the setting as it is now. */
export const shown = <T>(chosen: T | null, now: T): T => chosen ?? now;

/** Write the choice; nothing when the switch was not used. */
export async function writeChosen<T>(chosen: T | null, write: (value: T) => Promise<unknown>): Promise<void> {
  if (chosen !== null) await write(chosen);
}
