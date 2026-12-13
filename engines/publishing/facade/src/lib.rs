//! Publishing engine facade: `publishing.cite` and `publishing.export` on the bus.
//!
//! A paper of the library is read through the Workspace engine (its record) and the Document
//! engine (the PDF's subject line, for journal and year); everything else is the pure core.
#![deny(missing_docs)]

use std::sync::{Arc, Weak};

use ep_bus::{Bus, CommandError, Cx, Envelope, Permission, RegisterError, Spec, Stability};
use ep_document_contract::{MetadataRequest, PdfMetadata, Reference};
use ep_publishing_contract::{
    CiteRequest, Cited, ExportRequest, Exported, Item, LibraryExport, Source, commands as cmd,
    errors,
};
use ep_workspace_contract::Paper;
use parking_lot::RwLock;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

mod library;
mod notes;

/// Where a stored file is on disk (given by the host; the Workspace engine keeps the files).
pub type FilePath = Arc<dyn Fn(&ep_types::Hash) -> Option<std::path::PathBuf> + Send + Sync>;

/// The engine.
#[derive(Default)]
pub struct Publishing {
    bus: RwLock<Weak<Bus>>,
    files: RwLock<Option<FilePath>>,
}

fn failed(kind: &str, message: impl Into<String>) -> CommandError {
    CommandError::Failed {
        kind: kind.into(),
        message: message.into(),
    }
}

impl Publishing {
    /// A new engine.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Where stored files are, for `export_library` (without it, PDFs cannot be written).
    pub fn use_files(&self, files: FilePath) {
        *self.files.write() = Some(files);
    }

    async fn call<T: DeserializeOwned>(
        &self,
        cx: &Cx,
        command: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        let bus = self
            .bus
            .read()
            .upgrade()
            .ok_or_else(|| failed("io", "the bus is gone"))?;
        let env = Envelope::new(command, input);
        let id = env.id;
        let v = tokio::select! {
            r = bus.call(env) => r?,
            () = cx.cancel.cancelled() => {
                bus.cancel(id);
                return Err(CommandError::Cancelled);
            }
        };
        serde_json::from_value(v).map_err(|e| failed("bad_output", format!("{command}: {e}")))
    }

    /// The items of `sources`, in order: papers read from the library, given items completed
    /// from their printed entry.
    async fn items(&self, cx: &Cx, sources: Vec<Source>) -> Result<Vec<Item>, CommandError> {
        if sources.is_empty() {
            return Err(failed(errors::EMPTY, "nothing to cite"));
        }
        let mut items = Vec::with_capacity(sources.len());
        for s in sources {
            let item = match s {
                Source::Item { mut item } => {
                    ep_publishing_core::complete(&mut item);
                    *item
                }
                Source::Reference { paper, index } => {
                    let p = self.paper(cx, paper).await?;
                    let list: Vec<Reference> = self
                        .call(
                            cx,
                            ep_document_contract::commands::REFERENCES,
                            json!({ "file": p.file }),
                        )
                        .await?;
                    let r = list
                        .into_iter()
                        .find(|r| r.index == index)
                        .ok_or_else(|| failed(errors::NOT_FOUND, format!("no entry {index}")))?;
                    let mut item = Item {
                        title: r.title.clone().unwrap_or_else(|| r.text.clone()),
                        authors: r.authors,
                        year: r.year,
                        doi: r.doi,
                        url: r.url,
                        text: Some(r.text),
                        ..Item::default()
                    };
                    ep_publishing_core::complete(&mut item);
                    item
                }
                Source::Paper { paper } => {
                    let p = self.paper(cx, paper).await?;
                    let meta: Option<PdfMetadata> = self
                        .call(
                            cx,
                            ep_document_contract::commands::METADATA,
                            serde_json::to_value(MetadataRequest {
                                file: p.file.clone(),
                            })
                            .unwrap_or_default(),
                        )
                        .await
                        .ok();
                    let title = p.title.clone().unwrap_or_else(|| {
                        p.original_name
                            .trim_end_matches(".pdf")
                            .trim_end_matches(".PDF")
                            .to_string()
                    });
                    ep_publishing_core::of_paper(
                        &title,
                        &p.authors,
                        p.doi.as_deref(),
                        meta.as_ref().and_then(|m| m.subject.as_deref()),
                    )
                }
            };
            items.push(item);
        }
        Ok(items)
    }

    async fn paper(&self, cx: &Cx, paper: ep_types::PaperId) -> Result<Paper, CommandError> {
        self.call(
            cx,
            ep_workspace_contract::commands::GET_PAPER,
            json!({ "id": paper }),
        )
        .await
        .map_err(|e| failed(errors::NOT_FOUND, e.to_string()))
    }

    async fn cite(&self, cx: &Cx, i: CiteRequest) -> Result<Cited, CommandError> {
        let items = self.items(cx, i.sources).await?;
        Ok(Cited {
            entries: ep_publishing_core::cite(&items, i.style),
        })
    }

    async fn export(&self, cx: &Cx, i: ExportRequest) -> Result<Exported, CommandError> {
        let items = self.items(cx, i.sources).await?;
        Ok(ep_publishing_core::export(&items, i.format))
    }

    /// Register the commands.
    ///
    /// # Errors
    /// A command of the same name is already registered.
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        *self.bus.write() = Arc::downgrade(bus);
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::CITE,
                summary: "Citations of papers or references in a style (APA, IEEE, Chicago, ACS, Vancouver, Harvard, MLA)",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: CiteRequest| {
                let me = me.clone();
                async move { me.cite(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPORT,
                summary: "Papers or references as a reference file (BibTeX, RIS, CSL-JSON, EndNote XML)",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: ExportRequest| {
                let me = me.clone();
                async move { me.export(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPORT_LIBRARY,
                summary: "The library as a folder of files: PDFs with their annotations, notes as Markdown, a .bib",
                stability: Stability::Experimental,
                permission: Permission::create(),
            },
            move |cx, i: LibraryExport| {
                let me = me.clone();
                async move { me.export_library(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPORT_NOTES,
                summary: "A paper's highlights and notes as Markdown or Typst, with citations and pages, and its BibTeX",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: ep_publishing_contract::NotesExport| {
                let me = me.clone();
                async move { me.export_notes(&cx, i).await }
            },
        )?;
        Ok(())
    }
}
