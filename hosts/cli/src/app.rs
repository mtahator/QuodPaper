//! Builder and wiring for the CLI host: the engines this host offers, composed on one bus.

use std::path::Path;
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_document_contract::PdfMetadata;
use ep_workspace_contract::{Added, Paper, commands as ws};
use serde_json::{Value, json};

pub struct App {
    pub bus: Arc<Bus>,
    engines: ep_app::App,
}

impl App {
    pub fn build() -> anyhow::Result<Self> {
        Self::with_dirs(ep_app::app_dirs()?)
    }

    /// Every engine; language models from `EP_LLM_DIR` only.
    pub fn with_dirs(dirs: Arc<dyn ep_os::AppDirs>) -> anyhow::Result<Self> {
        let engines = ep_app::App::builder(dirs).realization().build()?;
        Ok(Self {
            bus: engines.bus.clone(),
            engines,
        })
    }

    /// Open the project (or the default library) unless the command itself opens one.
    pub async fn open(&self, project: Option<&Path>, command: &str) -> Result<(), CommandError> {
        let opens_itself = [
            ws::CREATE_PROJECT,
            ws::OPEN_PROJECT,
            ws::OPEN_DEFAULT_LIBRARY,
            ws::CLASSIFY,
        ]
        .contains(&command);
        if opens_itself {
            return Ok(());
        }
        self.engines.open(project).await
    }

    /// Add a PDF, then read and record its metadata (the host chains the two engines).
    pub async fn import(&self, file: &Path) -> Result<Paper, CommandError> {
        let added: Added = typed(
            self.bus
                .call(Envelope::new(ws::ADD_FILE, json!({ "path": file })))
                .await?,
        )?;
        if added.already_present && added.paper.metadata_source.is_some() {
            return Ok(added.paper);
        }
        let meta: PdfMetadata = typed(
            self.bus
                .call(Envelope::new(
                    ep_document_contract::commands::METADATA,
                    json!({ "file": added.paper.file }),
                ))
                .await?,
        )?;
        let input = json!({
            "id": added.paper.id,
            "title": meta.title,
            "authors": if meta.authors.is_empty() { Value::Null } else { json!(meta.authors) },
            "doi": meta.doi,
            "pages": meta.pages,
            "source": "pdf-info",
        });
        typed(
            self.bus
                .call(Envelope::new(ws::SET_PAPER_METADATA, input))
                .await?,
        )
    }
}

fn typed<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, CommandError> {
    serde_json::from_value(v).map_err(|e| CommandError::failed("output", e))
}

/// One file per command: `<dir>/<command>.json` with input and output schemas.
pub fn write_schemas(bus: &Bus, dir: &Path) -> anyhow::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let commands = bus.commands();
    for c in &commands {
        let doc = json!({
            "command": c.name,
            "summary": c.summary,
            "stability": c.stability,
            "permission": c.permission,
            "streaming": c.streaming,
            "input": c.input_schema,
            "output": c.output_schema,
        });
        std::fs::write(
            dir.join(format!("{}.json", c.name)),
            serde_json::to_string_pretty(&doc)? + "\n",
        )?;
    }
    // Types every caller needs: the envelope, errors and command descriptions.
    let bus = json!({ "types": {
        "Envelope": schemars::schema_for!(ep_bus::Envelope),
        "CommandError": schemars::schema_for!(ep_bus::CommandError),
        "CommandInfo": schemars::schema_for!(ep_bus::CommandInfo),
    }});
    std::fs::write(
        dir.join("_bus.json"),
        serde_json::to_string_pretty(&bus)? + "\n",
    )?;
    Ok(commands.len())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[tokio::test]
    async fn import_chains_add_and_metadata() {
        let d = tempfile::tempdir().expect("tmp");
        let app =
            App::with_dirs(Arc::new(ep_os::fake::FakeDirs(d.path().to_path_buf()))).expect("app");
        app.open(None, ws::ADD_FILE).await.expect("default library");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/papers/fawiki-artificial-neural-network.pdf");
        let p = app.import(&fixture).await.expect("import");
        assert_eq!(p.metadata_source.as_deref(), Some("pdf-info"));
        assert!(p.pages.is_some_and(|n| n > 0));
        let again = app.import(&fixture).await.expect("again");
        assert_eq!(again.id, p.id);
        let n = write_schemas(&app.bus, &d.path().join("schemas")).expect("schemas");
        assert!(n >= 10);
    }
}
