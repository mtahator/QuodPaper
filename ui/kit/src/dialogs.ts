// The open dialogs, the top one last: only that one has the keys, and what is behind it has none. Pure.

const open: object[] = [];

/** A dialog opens; returns what closes it. */
export function openDialog(box: object): () => void {
  open.push(box);
  return () => {
    const at = open.lastIndexOf(box);
    if (at >= 0) open.splice(at, 1);
  };
}

/** The dialog that has the keys. */
export const topDialog = (): object | undefined => open.at(-1);

/** A dialog is open: the keys of what is behind it must do nothing, wherever the focus is. */
export const dialogOpen = (): boolean => open.length > 0;
