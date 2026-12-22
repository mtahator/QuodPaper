//! `QuodPaper` Reader — the Tauri host (P1.M1.HST.1).
//!
//! Builds the engines on one bus, exposes the bus to the window through two Tauri commands
//! (`bus_call`, `bus_cancel`) limited by `allowed-commands.json`, forwards hub events to the
//! window, and serves stored files through the `ep` scheme. No engine knows about Tauri.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blob;
mod curl;
mod models;
mod self_test;
mod shell;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_document::{BlobAccess, Document};
use ep_types::Hash;
use ep_workspace::Workspace;
use serde_json::Value;
use tauri::{Emitter, Manager, State};
use uuid::Uuid;

struct AppState {
    bus: Arc<Bus>,
    document: Arc<Document>,
    inference: Arc<ep_inference::Inference>,
    /// Where downloaded page models are kept.
    models_dir: PathBuf,
    /// Every folder with page models (bundled first).
    model_dirs: Vec<PathBuf>,
    allowed: HashSet<String>,
    workspace: Arc<Workspace>,
    shell: Arc<dyn ep_os::ShellOpen>,
    /// PDFs given on the command line, until the window takes them.
    pending: parking_lot::Mutex<Vec<String>>,
}

struct WorkspaceBlobs(Arc<Workspace>);

impl BlobAccess for WorkspaceBlobs {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        self.0.blob_path(hash)
    }
    fn put(
        &self,
        bytes: &[u8],
        media_type: ep_types::MediaType,
    ) -> std::io::Result<ep_types::BlobRef> {
        self.0.store_blob(bytes, media_type)
    }
    fn project(&self) -> Option<(String, PathBuf)> {
        self.0
            .project_folder()
            .map(|(id, dir)| (id.to_string(), dir))
    }
}

/// Call a bus command from the window.
#[tauri::command]
async fn bus_call(
    state: State<'_, AppState>,
    command: String,
    input: Value,
    deadline_ms: Option<u64>,
    approved: Vec<String>,
    id: Option<Uuid>,
) -> Result<Value, CommandError> {
    if !state.allowed.contains(&command) {
        return Err(CommandError::Denied {
            rule: "reader.allowed_commands".into(),
            reason: format!("{command} is not available in this window"),
        });
    }
    let mut env = Envelope::new(command, input);
    // The window may choose the id, so that it can cancel the call (`bus_cancel`).
    if let Some(id) = id {
        env.id = id;
    }
    env.deadline_ms = deadline_ms;
    env.approved = approved.into_iter().collect();
    state.bus.call(env).await
}

/// Which bridges to the Lab are on (P1.M7.BRG.2): a command shows only when its engine is on the
/// bus. The Reader registers no Realization engine, so the Lab's menu items stay hidden.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes managed state by value
fn host_bridges(state: State<'_, AppState>) -> serde_json::Value {
    let has = |name: &str| state.bus.commands().iter().any(|c| c.name == name);
    serde_json::json!({ "lab": has("realization.from_selection") })
}

/// Cancel a running call.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes managed state by value
fn bus_cancel(state: State<'_, AppState>, id: Uuid) -> bool {
    state.bus.cancel(id)
}

fn allowed_commands() -> anyhow::Result<HashSet<String>> {
    let v: Value = serde_json::from_str(include_str!("../allowed-commands.json"))?;
    Ok(v["main"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| c.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// App folders: `EP_DATA_DIR` (portable install, tests) or the user's standard folders.
fn dirs() -> anyhow::Result<Arc<dyn ep_os::AppDirs>> {
    match std::env::var_os("EP_DATA_DIR") {
        Some(root) => Ok(Arc::new(ep_os::RootDirs(PathBuf::from(root)))),
        None => os_dirs(),
    }
}

#[cfg(windows)]
fn os_dirs() -> anyhow::Result<Arc<dyn ep_os::AppDirs>> {
    Ok(Arc::new(ep_os_windows::WinDirs::new(ep_config::STORAGE)?))
}

#[cfg(unix)]
fn os_dirs() -> anyhow::Result<Arc<dyn ep_os::AppDirs>> {
    Ok(Arc::new(ep_os_unix::XdgDirs::new(ep_config::STORAGE)?))
}

/// Starts helper processes tied to the app's lifetime (ADR-009).
#[cfg(windows)]
fn spawner() -> anyhow::Result<Arc<dyn ep_os::ProcessSpawner>> {
    Ok(Arc::new(ep_os_windows::JobSpawner::new()?))
}

#[cfg(unix)]
#[allow(clippy::unnecessary_wraps)] // same signature on every system
fn spawner() -> anyhow::Result<Arc<dyn ep_os::ProcessSpawner>> {
    Ok(Arc::new(ep_os_unix::GroupSpawner::new()))
}

#[allow(clippy::too_many_lines)] // one place wires the whole app
fn main() -> anyhow::Result<()> {
    let dirs = dirs()?;
    let log_file = dirs.logs().join("reader.jsonl");
    let output = if cfg!(debug_assertions) {
        ep_telemetry::Output::Console
    } else {
        ep_telemetry::Output::JsonFile(&log_file)
    };
    let _ = ep_telemetry::init(output, "info");

    let bus = Arc::new(Bus::default());
    let renders = dirs.cache().join("renders");
    let dirs_for_models = dirs.clone();
    let workspace = Workspace::new(dirs);
    // Tests point the Zotero import at a stand-in port.
    if let Some(port) = std::env::var("EP_ZOTERO_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
    {
        workspace.use_zotero_port(port);
    }
    workspace.register(&bus)?;
    let pdfium = ep_document::find_pdfium().and_then(|d| match ep_document::start_pdfium(&d) {
        Ok(b) => Some(b),
        Err(e) => {
            tracing::error!(%e, "PDFium could not be loaded");
            None
        }
    });
    let document = Document::new(
        Arc::new(WorkspaceBlobs(workspace.clone())),
        pdfium,
        Some(&renders),
    )?;
    // New annotations carry the signed-in user's name as their author (`/T` in saved PDFs).
    if let Some(name) = std::env::var_os("USERNAME").or_else(|| std::env::var_os("USER")) {
        document.set_author(&name.to_string_lossy());
    }
    document.register(&bus)?;
    // Page models (layout) load when present; preparation works from the text alone otherwise.
    // Bundled models (text recognition) first, then the ones the user downloaded.
    let models_dir = models::models_dir(dirs_for_models.as_ref());
    let model_dirs: Vec<PathBuf> = ep_document::bundled_models_dir()
        .into_iter()
        .chain([models_dir.clone()])
        .collect();
    if let Err(e) = document.load_page_models(&model_dirs) {
        tracing::warn!(%e, "page models could not be loaded");
    }

    // Language models (M5, ADR-005): GGUF files in the app's `models/llm` folder (and
    // `EP_LLM_DIR`), run by the llama.cpp build next to the app or in `.natives` (development).
    let llm_dirs: Vec<PathBuf> = std::env::var_os("EP_LLM_DIR")
        .map(PathBuf::from)
        .into_iter()
        .chain([models_dir.join("llm")])
        .collect();
    let inference = ep_inference::Inference::new(
        llm_dirs,
        ep_inference::runtime_dirs(),
        spawner()?,
        Some(dirs_for_models.logs().join("llama-server.log")),
        Some(models_dir.join("llm.json")),
    );
    for dir in models::take_old_llm_folders(&models_dir) {
        if let Err(e) = inference.add_folder(&dir) {
            tracing::warn!(%e, "a model folder could not be taken over");
        }
    }
    #[cfg(windows)]
    inference.use_machine(Arc::new(ep_os_windows::WinMachine));
    #[cfg(unix)]
    inference.use_machine(Arc::new(ep_os_unix::UnixMachine));
    // Servers' keys live in Windows Credential Manager or the Linux desktop's keyring; tests keep
    // them in memory instead.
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
    let shown = document.clone();
    inference.use_pictures(Arc::new(move |h| shown.render_path(h)));
    inference.register(&bus)?;
    let knowledge = ep_knowledge::Knowledge::new();
    #[cfg(windows)]
    knowledge.use_machine(Arc::new(ep_os_windows::WinMachine));
    #[cfg(unix)]
    knowledge.use_machine(Arc::new(ep_os_unix::UnixMachine));
    // Scholarly sources (M6 KNO.7): asked only when the person allows it in Settings. End-to-end
    // checks answer from recorded replies (`EP_SCHOLAR_REPLAY`) and never reach the network.
    let sources: Arc<dyn ep_knowledge_adapter_scholar::Fetch> =
        match std::env::var_os("EP_SCHOLAR_REPLAY") {
            Some(dir) => Arc::new(ep_knowledge_adapter_scholar::Recorded::new(PathBuf::from(
                dir,
            ))),
            None => Arc::new(ep_knowledge_adapter_scholar::Http::new(None)),
        };
    knowledge.use_scholar(
        sources,
        Some(dirs_for_models.config().join("knowledge.json")),
    );
    knowledge.register(&bus)?;
    ep_understanding::Understanding::new().register(&bus)?;
    // Connections (Stage E): knowledge packs in the app's data folder, shared by all projects.
    ep_connections::Connections::for_projects(dirs_for_models.data().join("packs"))
        .register(&bus)?;
    // Tools over papers, above the other engines (docs/design/harness-2026-12-22.md).
    ep_orchestration::Orchestration::new().register(&bus)?;
    let publishing = ep_publishing::Publishing::new();
    let files_ws = workspace.clone();
    publishing.use_files(Arc::new(move |h: &Hash| files_ws.blob_path(h)));
    publishing.register(&bus)?;

    // `--self-test <pdf>`: prepare a paper and exit, without a window (plan C11).
    if let Some(pdf) = self_test::arg(&std::env::args().collect::<Vec<_>>()) {
        let code = tauri::async_runtime::block_on(self_test::run(&bus, &pdf))?;
        std::process::exit(code);
    }

    #[cfg(windows)]
    let os_shell: Arc<dyn ep_os::ShellOpen> = Arc::new(ep_os_windows::WinShell);
    #[cfg(unix)]
    let os_shell: Arc<dyn ep_os::ShellOpen> = Arc::new(ep_os_unix::XdgShell);
    shell::clean_downloads();
    let startup_files = shell::pdf_args(&std::env::args().collect::<Vec<_>>());
    // Which program started the app and with what: a file that opens at launch can be traced
    // to whatever passed it (a shortcut, Explorer, another app).
    #[cfg(windows)]
    let started_by = ep_os_windows::parent_program();
    #[cfg(unix)]
    let started_by: Option<String> = None;
    tracing::info!(
        started_by = started_by.as_deref().unwrap_or("?"),
        files = ?startup_files,
        "launch"
    );

    let protocol_ws = workspace.clone();
    let protocol_doc = document.clone();
    let events_bus = bus.clone();
    let warm_bus = bus.clone();
    let listening = knowledge.clone();
    let mut builder = tauri::Builder::default();
    // One window per user; a run with its own data folder (tests, EP_DATA_DIR) is separate, so
    // it can run next to the user's own Reader.
    if std::env::var_os("EP_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            shell::on_second_instance(app, &args);
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            bus,
            document: document.clone(),
            inference: inference.clone(),
            models_dir,
            model_dirs,
            allowed: allowed_commands()?,
            workspace: workspace.clone(),
            shell: os_shell,
            pending: parking_lot::Mutex::new(startup_files),
        })
        .register_asynchronous_uri_scheme_protocol("ep", move |_ctx, request, responder| {
            let (ws, doc) = (protocol_ws.clone(), protocol_doc.clone());
            std::thread::spawn(move || responder.respond(blob::serve(&ws, &doc, &request)));
        })
        .invoke_handler(tauri::generate_handler![
            bus_call,
            bus_cancel,
            shell::open_external,
            shell::open_paper_externally,
            shell::print_paper,
            shell::take_pending_files,
            shell::download_pdf,
            models::fetch_model,
            models::remove_model,
            models::llm_offer,
            models::fetch_llm,
            models::fetch_llm_url,
            shell::save_text_file,
            shell::save_paper_copy,
            host_bridges
        ])
        .setup(move |app| {
            // Explanations and annotation edits are kept as provenance (M6 PRV.1), from the runtime.
            tauri::async_runtime::spawn(async move { listening.listen() });
            // Hub events go to the window; the publisher never waits for the UI.
            let handle = app.handle().clone();
            let mut sub = events_bus.events().subscribe("");
            tauri::async_runtime::spawn(async move {
                loop {
                    match sub.recv().await {
                        ep_bus::Recv::Event(e) => {
                            let _ = handle.emit("bus-event", &e);
                        }
                        ep_bus::Recv::Missed(n) => {
                            let _ = handle.emit(
                                "bus-event",
                                serde_json::json!({ "kind": "bus.missed", "data": n, "at_ms": 0 }),
                            );
                        }
                        ep_bus::Recv::Closed => break,
                    }
                }
            });
            // The language model is made ready a moment after the window (when the user wants that),
            // so that the first answer does not wait for it.
            let warm = warm_bus.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let _ = warm
                    .call(ep_bus::Envelope::new(
                        "inference.warm",
                        serde_json::Value::Null,
                    ))
                    .await;
            });
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
