// Names of files the user saves (P1.M7.PUB.1–2). Pure.

/** A file name from a title: letters, digits, spaces and dashes. */
export const fileName = (title: string): string =>
  title.replace(/[^\p{L}\p{N} \-]+/gu, " ").replace(/\s+/g, " ").trim().slice(0, 80) || "paper";

/** The same folder as `path`, another file name. */
export const beside = (path: string, name: string): string => path.replace(/[^\\/]*$/, name);
