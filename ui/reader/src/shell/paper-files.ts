// A paper's files to keep elsewhere (P1.M7.PUB.1–2): a copy of the PDF with its annotations, and
// its highlights and notes as Markdown or Typst with a .bib beside them.

import type { Paper } from "@electropaper/bindings";
import { showToast, t } from "@electropaper/kit";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";

import { annotationsOf, saveIntoPdf } from "../annotations/state";
import { bus } from "../host";
import { titleOf } from "../library";
import { beside, fileName } from "./file-names";

/** Save a copy of the PDF with its annotations written in. Unsaved annotations are saved into the
 *  paper first (as Save into PDF does); returns the paper as it is now. */
export async function saveCopyWithAnnotations(paper: Paper): Promise<Paper> {
  const now = annotationsOf(paper.id)?.unsaved ? ((await saveIntoPdf(paper.id)) ?? paper) : paper;
  const path = await save({ title: t("paper_files.save_copy"), defaultPath: `${fileName(titleOf(now))}.pdf`, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (!path) return now;
  await invoke("save_paper_copy", { hash: now.file.hash, path });
  showToast(t("paper_files.saved", { path }));
  return now;
}

/** Save the paper's highlights and notes as Markdown or Typst, and its .bib beside them. */
export async function exportNotes(paper: Paper, format: "markdown" | "typst"): Promise<void> {
  const r = await bus("publishing.export_notes", { paper: paper.id, format });
  const path = await save({ title: t(`paper_files.notes_${format}`), defaultPath: `${r.key}.${r.extension}`, filters: [{ name: format === "markdown" ? "Markdown" : "Typst", extensions: [r.extension] }] });
  if (!path) return;
  await invoke("save_text_file", { path, contents: r.text });
  await invoke("save_text_file", { path: beside(path, `${r.key}.bib`), contents: r.bib });
  showToast(t("paper_files.saved", { path }));
}
