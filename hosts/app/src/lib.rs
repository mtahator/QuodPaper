//! The engines of `QuodPaper` composed on one bus, for every host (ADR-001: a host is a thin layer
//! over the engines).
//!
//! What every host needs is always there: the ports of this computer, the open library's files
//! for the Document engine, the render cache, and the person's network choice (so that an
//! air-gapped app is air-gapped from every program). What differs between hosts is an option of
//! the [`Builder`]. Tests give their own data folder and a stand-in model backend.
//!
//! ```no_run
//! # fn main() -> anyhow::Result<()> {
//! let app = ep_app::App::builder(ep_app::app_dirs()?).build()?;
//! # Ok(()) }
//! ```
#![deny(missing_docs)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_document::{BlobAccess, Document};
use ep_inference::Inference;
use ep_knowledge::Knowledge;
use ep_knowledge_adapter_scholar::{Fetch, Reply};
use ep_os::AppDirs;
use ep_types::{BlobRef, Hash, MediaType};
use ep_workspace::Workspace;
use futures::future::BoxFuture;
use serde_json::{Value, json};

/// The Document engine's view of the open library: managed copies, where new ones are stored, and
/// the project its own database is kept in.
#[derive(Debug)]
pub struct WorkspaceBlobs(pub Arc<Workspace>);

impl BlobAccess for WorkspaceBlobs {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        self.0.blob_path(hash)
    }
    fn put(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        self.0.store_blob(bytes, media_type)
    }
    fn project(&self) -> Option<(String, PathBuf)> {
        self.0
            .project_folder()
            .map(|(id, dir)| (id.to_string(), dir))
    }
}

/// App folders: `EP_DATA_DIR` (portable install, tests) or the user's standard folders.
///
/// # Errors
/// The system says no folder for this user.
pub fn app_dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    match std::env::var_os("EP_DATA_DIR") {
        Some(root) => Ok(Arc::new(ep_os::RootDirs(PathBuf::from(root)))),
        None => os_dirs(),
    }
}

#[cfg(windows)]
fn os_dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    Ok(Arc::new(ep_os_windows::WinDirs::new(ep_config::STORAGE)?))
}

#[cfg(unix)]
fn os_dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    Ok(Arc::new(ep_os_unix::XdgDirs::new(ep_config::STORAGE)?))
}

/// Where downloaded models live: `EP_MODELS_DIR`, or `models` in the app's data folder.
#[must_use]
pub fn models_dir(dirs: &dyn AppDirs) -> PathBuf {
    std::env::var_os("EP_MODELS_DIR").map_or_else(|| dirs.data().join("models"), PathBuf::from)
}

/// Starts helper processes tied to this program's lifetime (ADR-009).
#[cfg(windows)]
fn spawner() -> anyhow::Result<Arc<dyn ep_os::ProcessSpawner>> {
    Ok(Arc::new(ep_os_windows::JobSpawner::new()?))
}

#[cfg(unix)]
#[allow(clippy::unnecessary_wraps)] // same signature on every system
fn spawner() -> anyhow::Result<Arc<dyn ep_os::ProcessSpawner>> {
    Ok(Arc::new(ep_os_unix::GroupSpawner::new()))
}

fn machine() -> Arc<dyn ep_os::Machine> {
    #[cfg(windows)]
    return Arc::new(ep_os_windows::WinMachine);
    #[cfg(unix)]
    return Arc::new(ep_os_unix::UnixMachine);
}

/// No scholarly source is reached: for programs that never go to the network.
struct Offline;

impl Fetch for Offline {
    fn get<'a>(&'a self, _url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(async { Err("this program does not reach the network".to_string()) })
    }
}

/// Which language models the Inference engine sees.
enum Models {
    /// GGUF files of `EP_LLM_DIR` only; nothing kept, no servers.
    Environment,
    /// The app's: its `models/llm` folder, the person's choices and servers, their keys.
    App,
    /// An engine made by the caller (tests).
    Given(Arc<Inference>),
}

/// Composes an [`App`]. Start with [`App::builder`].
#[allow(clippy::struct_excessive_bools, clippy::option_option)] // independent choices; pdf: not said, or none
pub struct Builder {
    dirs: Arc<dyn AppDirs>,
    pdf: Option<Option<Arc<dyn ep_document::Backend>>>,
    models: Models,
    library_only: bool,
    read_only: bool,
    page_models: bool,
    realization: bool,
    author: Option<String>,
    zotero_port: Option<u16>,
    scholar: Option<Arc<dyn Fetch>>,
}

impl Builder {
    /// The app's language models: the `models/llm` folder (and `EP_LLM_DIR`), the choices and
    /// servers the person set up, and their keys (in memory when `EP_KEYSTORE=memory`). Without
    /// this, only the models of `EP_LLM_DIR` are seen.
    #[must_use]
    pub fn app_models(mut self) -> Self {
        self.models = Models::App;
        self
    }

    /// Use this Inference engine (tests: `Inference::with_backend`).
    #[must_use]
    pub fn inference(mut self, inference: Arc<Inference>) -> Self {
        self.models = Models::Given(inference);
        self
    }

    /// Use this PDF library, or none, instead of looking for `PDFium`.
    #[must_use]
    pub fn pdf(mut self, pdf: Option<Arc<dyn ep_document::Backend>>) -> Self {
        self.pdf = Some(pdf);
        self
    }

    /// Only the Workspace and Document engines, and Knowledge to say what must stay on this
    /// computer: no language models, nothing built on them.
    #[must_use]
    pub fn library_only(mut self) -> Self {
        self.library_only = true;
        self
    }

    /// Open libraries to read them: nothing is deleted on opening and nothing is written to the
    /// library's history, so another program that has it open is not disturbed.
    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// Load the page models (text recognition, layout, formulas) that are there.
    #[must_use]
    pub fn page_models(mut self) -> Self {
        self.page_models = true;
        self
    }

    /// Also the Realization stub (its contract is in the schemas).
    #[must_use]
    pub fn realization(mut self) -> Self {
        self.realization = true;
        self
    }

    /// The author written on new annotations.
    #[must_use]
    pub fn author(mut self, name: impl Into<String>) -> Self {
        self.author = Some(name.into());
        self
    }

    /// Ask Zotero's local API on this port.
    #[must_use]
    pub fn zotero_port(mut self, port: u16) -> Self {
        self.zotero_port = Some(port);
        self
    }

    /// Reach scholarly sources through `fetch`, when the person allows it. Without this the
    /// program never reaches them.
    #[must_use]
    pub fn scholar(mut self, fetch: Arc<dyn Fetch>) -> Self {
        self.scholar = Some(fetch);
        self
    }

    /// Make the engines and register them on a new bus.
    ///
    /// # Errors
    /// A cache folder cannot be made, a command is registered twice, or helper processes cannot
    /// be started on this system.
    pub fn build(self) -> anyhow::Result<App> {
        let dirs = self.dirs;
        let bus = Arc::new(Bus::default());
        let renders = dirs.cache().join("renders");
        let models_dir = models_dir(dirs.as_ref());
        // Models shipped with the app (text recognition) first, then downloaded ones.
        let model_dirs: Vec<PathBuf> = ep_document::bundled_models_dir()
            .into_iter()
            .chain([models_dir.clone()])
            .collect();

        let workspace = Workspace::new(dirs.clone());
        if self.read_only {
            workspace.read_only();
        }
        if let Some(port) = self.zotero_port {
            workspace.use_zotero_port(port);
        }
        workspace.register(&bus)?;

        let pdf = self.pdf.unwrap_or_else(|| {
            ep_document::find_pdfium().and_then(|d| match ep_document::start_pdfium(&d) {
                Ok(b) => Some(b),
                Err(e) => {
                    tracing::error!(%e, "PDFium could not be loaded");
                    None
                }
            })
        });
        let document = Document::new(
            Arc::new(WorkspaceBlobs(workspace.clone())),
            pdf,
            Some(&renders),
        )?;
        if let Some(name) = &self.author {
            document.set_author(name);
        }
        document.register(&bus)?;
        if self.page_models
            && let Err(e) = document.load_page_models(&model_dirs)
        {
            tracing::warn!(%e, "page models could not be loaded");
        }

        let inference = if self.library_only {
            None
        } else {
            let inference = language_models(self.models, dirs.as_ref(), &models_dir)?;
            inference.use_machine(machine());
            let shown = document.clone();
            inference.use_pictures(Arc::new(move |h| shown.render_path(h)));
            inference.register(&bus)?;
            Some(inference)
        };

        let knowledge = Knowledge::new();
        knowledge.use_machine(machine());
        knowledge.use_scholar(
            self.scholar.unwrap_or_else(|| Arc::new(Offline)),
            Some(dirs.config().join("knowledge.json")),
        );
        knowledge.register(&bus)?;

        let mut connections = None;
        if !self.library_only {
            ep_understanding::Understanding::new().register(&bus)?;
            // Knowledge packs live in the app's data folder, shared by all projects.
            let c = ep_connections::Connections::for_projects(dirs.data().join("packs"));
            c.register(&bus)?;
            connections = Some(c);
            // Tools over papers, above the other engines (docs/design/harness-2026-12-22.md).
            ep_orchestration::Orchestration::new().register(&bus)?;
            let publishing = ep_publishing::Publishing::new();
            let files = workspace.clone();
            publishing.use_files(Arc::new(move |h: &Hash| files.blob_path(h)));
            publishing.register(&bus)?;
            if self.realization {
                ep_realization::RealizationStub::new().register(&bus)?;
            }
        }
        Ok(App {
            bus,
            workspace,
            document,
            inference,
            knowledge,
            connections,
            models_dir,
            model_dirs,
        })
    }
}

fn language_models(
    models: Models,
    dirs: &dyn AppDirs,
    models_dir: &Path,
) -> anyhow::Result<Arc<Inference>> {
    let from_env = std::env::var_os("EP_LLM_DIR").map(PathBuf::from);
    Ok(match models {
        Models::Given(inference) => inference,
        Models::Environment => Inference::new(
            from_env.into_iter().collect(),
            ep_inference::runtime_dirs(),
            spawner()?,
            None,
            None,
        ),
        Models::App => {
            let inference = Inference::new(
                from_env
                    .into_iter()
                    .chain([models_dir.join("llm")])
                    .collect(),
                ep_inference::runtime_dirs(),
                spawner()?,
                Some(dirs.logs().join("llama-server.log")),
                Some(models_dir.join("llm.json")),
            );
            for dir in take_old_llm_folders(models_dir) {
                if let Err(e) = inference.add_folder(&dir) {
                    tracing::warn!(%e, "a model folder could not be taken over");
                }
            }
            // Servers' keys live in Windows Credential Manager or the Linux desktop's keyring;
            // tests keep them in memory instead.
            if std::env::var("EP_KEYSTORE").as_deref() == Ok("memory") {
                inference.use_keys(Arc::new(ep_os::fake::MemoryKeyStore::default()));
            } else {
                #[cfg(windows)]
                inference.use_keys(Arc::new(ep_os_windows::CredentialStore::new(
                    ep_config::STORAGE,
                )));
                #[cfg(unix)]
                inference.use_keys(Arc::new(ep_os_unix::SecretStore::new(ep_config::STORAGE)));
            }
            inference
        }
    })
}

/// Model folders added before the engine kept them itself (2026-11-24); handed over once.
fn take_old_llm_folders(models_dir: &Path) -> Vec<PathBuf> {
    let file = models_dir.join("llm-folders.txt");
    let Ok(text) = std::fs::read_to_string(&file) else {
        return vec![];
    };
    let _ = std::fs::remove_file(&file);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The engines on their bus.
pub struct App {
    /// Every registered command.
    pub bus: Arc<Bus>,
    /// The library.
    pub workspace: Arc<Workspace>,
    /// Documents.
    pub document: Arc<Document>,
    /// Language models; none with [`Builder::library_only`].
    pub inference: Option<Arc<Inference>>,
    /// Passages, chat and summaries (a host that lives on calls `listen`).
    pub knowledge: Arc<Knowledge>,
    /// The map and the links between papers; none with [`Builder::library_only`] (a host that lives
    /// on runs `prepare_ahead`).
    pub connections: Option<Arc<ep_connections::Connections>>,
    /// Where downloaded models are kept.
    pub models_dir: PathBuf,
    /// Every folder with page models (bundled first).
    pub model_dirs: Vec<PathBuf>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("workspace", &self.workspace)
            .finish_non_exhaustive()
    }
}

impl App {
    /// The engines over these app folders.
    #[must_use]
    pub fn builder(dirs: Arc<dyn AppDirs>) -> Builder {
        Builder {
            dirs,
            pdf: None,
            models: Models::Environment,
            library_only: false,
            read_only: false,
            page_models: false,
            realization: false,
            author: None,
            zotero_port: None,
            scholar: None,
        }
    }

    /// Open the library or project in `folder`, or the default library.
    ///
    /// # Errors
    /// The folder is not a library this app can open.
    pub async fn open(&self, folder: Option<&Path>) -> Result<(), CommandError> {
        let env = match folder {
            Some(p) => Envelope::new("workspace.open_project", json!({ "folder": p })),
            None => Envelope::new("workspace.open_default_library", Value::Null),
        };
        self.bus.call(env).await.map(|_| ())
    }
}
