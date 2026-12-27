// The question of the document engine for a drawing, and bytes as text for its answer.

export interface Ask {
  id: number;
  latex: string;
  picture: boolean;
}

/** The question in an event, if it is one. */
export function asked(data: unknown): Ask | null {
  const d = data as Partial<Ask> | null;
  return d && typeof d.id === "number" && typeof d.latex === "string" ? { id: d.id, latex: d.latex, picture: d.picture === true } : null;
}

/** Bytes as Base64, in parts: a call takes only so many arguments. */
export function toBase64(b: Uint8Array): string {
  let s = "";
  for (let i = 0; i < b.length; i += 0x6000) s += String.fromCharCode(...b.subarray(i, i + 0x6000));
  return btoa(s);
}
