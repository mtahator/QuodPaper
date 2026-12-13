//! `publishing.export_notes` (P1.M7.PUB.1): a paper's highlights and notes as Markdown or Typst,
//! with citations and pages, and its BibTeX entry.

use ep_bus::{CommandError, Cx};
use ep_document_contract::{AnnotationSet, PaperFile, commands as doc};
use ep_publishing_contract::{Format, NotesExport, NotesExported, NotesFormat, Source, Style};
use ep_publishing_core::notes::{self, NotesFormat as Written};
use ep_workspace_contract::{PaperNotes, commands as ws};
use serde_json::json;

use crate::Publishing;
use crate::library::marks_of;

impl Publishing {
    /// The notes document of a paper.
    ///
    /// # Errors
    /// `not_found`, or the errors of the engines asked.
    pub(crate) async fn export_notes(
        &self,
        cx: &Cx,
        i: NotesExport,
    ) -> Result<NotesExported, CommandError> {
        let p = self.paper(cx, i.paper).await?;
        let items = self.items(cx, vec![Source::Paper { paper: p.id }]).await?;
        let bib = ep_publishing_core::export(&items, Format::Bibtex);
        let key = bib.keys.first().cloned().unwrap_or_else(|| "paper".into());
        let reference = ep_publishing_core::cite(&items, Style::Apa)
            .into_iter()
            .next()
            .map(|e| e.text)
            .unwrap_or_default();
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
        let n: PaperNotes = self
            .call(cx, ws::GET_NOTES, json!({ "paper": p.id }))
            .await?;
        let title = p.title.clone().unwrap_or_else(|| p.original_name.clone());
        let (f, extension) = match i.format {
            NotesFormat::Markdown => (Written::Markdown, "md"),
            NotesFormat::Typst => (Written::Typst, "typ"),
        };
        Ok(NotesExported {
            text: notes::notes_document(&title, &reference, &key, &marks_of(&set), &n.text, f),
            extension: extension.into(),
            bib: bib.text,
            key,
        })
    }
}
