//! `publishing.export_library` (plan 2026-12-12 C10): the library as a folder that works without
//! the app — PDFs with their annotations, notes as Markdown, the marks page by page, a `.bib`.

use std::path::Path;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{Annotated, AnnotationSet, PaperFile, commands as doc};
use ep_publishing_contract::{Format, LibraryExport, LibraryExported, Source, errors};
use ep_publishing_core::library::{self, Mark};
use ep_workspace_contract::{Paper, PaperNotes, commands as ws};
use serde_json::json;

use crate::{Publishing, failed};

fn io(e: &std::io::Error) -> CommandError {
    failed(errors::IO, e.to_string())
}

/// Write a file of the folder; `rel` uses `/`.
fn write(
    folder: &Path,
    rel: &str,
    bytes: &[u8],
    files: &mut Vec<String>,
) -> Result<(), CommandError> {
    let to = folder.join(rel);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io(&e))?;
    }
    std::fs::write(&to, bytes).map_err(|e| io(&e))?;
    files.push(rel.to_string());
    Ok(())
}

impl Publishing {
    /// Write the library (or the papers given) into a folder.
    ///
    /// # Errors
    /// `empty` (no papers), `not_found`, `io`, or the errors of the engines asked.
    pub(crate) async fn export_library(
        &self,
        cx: &Cx,
        i: LibraryExport,
    ) -> Result<LibraryExported, CommandError> {
        let path_of = self
            .files
            .read()
            .clone()
            .ok_or_else(|| failed(errors::IO, "the stored files cannot be reached"))?;
        let papers: Vec<Paper> = match i.papers {
            Some(ids) => {
                let mut v = Vec::with_capacity(ids.len());
                for id in ids {
                    v.push(self.paper(cx, id).await?);
                }
                v
            }
            None => self.call(cx, ws::LIST_PAPERS, json!({})).await?,
        };
        if papers.is_empty() {
            return Err(failed(errors::EMPTY, "no papers to export"));
        }
        let sources = papers
            .iter()
            .map(|p| Source::Paper { paper: p.id })
            .collect();
        let items = self.items(cx, sources).await?;
        let bib = ep_publishing_core::export(&items, Format::Bibtex);
        let folder = Path::new(&i.folder);
        std::fs::create_dir_all(folder).map_err(|e| io(&e))?;
        let mut files = vec![];
        let (mut annotated, mut notes) = (0, 0);
        for (p, key) in papers.iter().zip(&bib.keys) {
            let (written, has_notes) = self
                .export_paper(cx, &*path_of, folder, p, key, &mut files)
                .await?;
            annotated += u32::from(written);
            notes += u32::from(has_notes);
        }
        let text = library::bib_with_files(&bib.text, &bib.keys);
        write(folder, "library.bib", text.as_bytes(), &mut files)?;
        write(
            folder,
            "README.md",
            library::readme(papers.len()).as_bytes(),
            &mut files,
        )?;
        files.sort();
        Ok(LibraryExported {
            folder: i.folder,
            papers: u32::try_from(papers.len()).unwrap_or(u32::MAX),
            annotated,
            notes,
            files,
        })
    }

    /// One paper: its PDF, its marks and its notes. Says whether annotations were written in and
    /// whether it has notes.
    async fn export_paper(
        &self,
        cx: &Cx,
        path_of: &(dyn Fn(&ep_types::Hash) -> Option<std::path::PathBuf> + Send + Sync),
        folder: &Path,
        p: &Paper,
        key: &str,
        files: &mut Vec<String>,
    ) -> Result<(bool, bool), CommandError> {
        let set: AnnotationSet = self
            .call(
                cx,
                doc::ANNOTATIONS,
                serde_json::to_value(PaperFile {
                    paper: p.id,
                    file: p.file.clone(),
                })
                .unwrap_or_default(),
            )
            .await?;
        // Annotations not yet in the PDF are saved into it first, as "Save into PDF" does: the
        // paper then points at the new version, and the exported PDF is the paper's own file.
        let marked = set.unsaved || set.annotations.iter().any(|a| !a.pristine);
        let file = if marked {
            let a: Annotated = self
                .call(
                    cx,
                    doc::ANNOTATE,
                    serde_json::to_value(PaperFile {
                        paper: p.id,
                        file: p.file.clone(),
                    })
                    .unwrap_or_default(),
                )
                .await?;
            let saved: Paper = self
                .call(
                    cx,
                    ws::SET_PAPER_FILE,
                    json!({ "id": p.id, "file": a.file }),
                )
                .await?;
            saved.file
        } else {
            p.file.clone()
        };
        let from = path_of(&file.hash).ok_or_else(|| {
            failed(
                errors::NOT_FOUND,
                format!("the file of {} is missing", p.id),
            )
        })?;
        let bytes = std::fs::read(&from).map_err(|e| io(&e))?;
        write(folder, &library::pdf_path(key), &bytes, files)?;
        if !set.annotations.is_empty() {
            let marks: Vec<Mark> = set
                .annotations
                .iter()
                .map(|a| Mark {
                    page: a.page,
                    y: a.rect.y0.min(a.rect.y1),
                    kind: if a.parent.is_some() {
                        "reply".into()
                    } else {
                        serde_json::to_value(a.kind)
                            .ok()
                            .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
                            .unwrap_or_default()
                    },
                    text: a.text.clone(),
                    body: a.body.clone(),
                })
                .collect();
            let title = p.title.clone().unwrap_or_else(|| p.original_name.clone());
            let text = library::highlights_file(&title, key, &marks);
            write(
                folder,
                &format!("highlights/{key}.md"),
                text.as_bytes(),
                files,
            )?;
        }
        let n: PaperNotes = self
            .call(cx, ws::GET_NOTES, json!({ "paper": p.id }))
            .await?;
        if !n.text.trim().is_empty() {
            let text = library::notes_file(&n.text, key);
            write(folder, &format!("notes/{key}.md"), text.as_bytes(), files)?;
        }
        Ok((marked, !n.text.trim().is_empty()))
    }
}
