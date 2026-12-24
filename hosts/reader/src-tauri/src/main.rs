//! `QuodPaper` Reader — the Tauri host (P1.M1.HST.1).
//!
//! Builds the engines on one bus, exposes the bus to the window through two Tauri commands
//! (`bus_call`, `bus_cancel`) limited by `allowed-commands.json`, forwards hub events to the
//! window, and serves stored files through the `ep` scheme. No engine knows about Tauri.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blob;
mod curl;
mod downloads;
mod models;
mod self_test;
mod shell;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_document::Document;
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
    /// Model downloads under way.
    downloads: downloads::Downloads,
    /// PDFs given on the command line, until the window takes them.
    pending: parking_lot::Mutex<Vec<String>>,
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

#[allow(clippy::too_many_lines)] // one place wires the whole app
fn main() -> anyhow::Result<()> {
    let dirs = ep_app::app_dirs()?;
    let log_file = dirs.logs().join("reader.jsonl");
    let output = if cfg!(debug_assertions) {
        ep_telemetry::Output::Console
    } else {
        ep_telemetry::Output::JsonFile(&log_file)
    };
    let _ = ep_telemetry::init(output, "info");

    // Scholarly sources (M6 KNO.7): asked only when the person allows it in Settings. End-to-end
    // checks answer from recorded replies (`EP_SCHOLAR_REPLAY`) and never reach the network.
    let sources: Arc<dyn ep_knowledge_adapter_scholar::Fetch> =
        match std::env::var_os("EP_SCHOLAR_REPLAY") {
            Some(dir) => Arc::new(ep_knowledge_adapter_scholar::Recorded::new(PathBuf::from(
                dir,
            ))),
            None => Arc::new(ep_knowledge_adapter_scholar::Http::new(None)),
        };
    let mut engines = ep_app::App::builder(dirs.clone())
        .app_models()
        .page_models()
        .scholar(sources);
    // New annotations carry the signed-in user's name as their author (`/T` in saved PDFs).
    if let Some(name) = std::env::var_os("USERNAME").or_else(|| std::env::var_os("USER")) {
        engines = engines.author(name.to_string_lossy());
    }
    // Tests point the Zotero import at a stand-in port.
    if let Some(port) = std::env::var("EP_ZOTERO_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
    {
        engines = engines.zotero_port(port);
    }
    let ep_app::App {
        bus,
        workspace,
        document,
        inference,
        knowledge,
        connections,
        models_dir,
        model_dirs,
    } = engines.build()?;
    let inference = inference.ok_or_else(|| anyhow::anyhow!("no inference engine"))?;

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
            inference,
            models_dir,
            model_dirs,
            allowed: allowed_commands()?,
            workspace: workspace.clone(),
            shell: os_shell,
            downloads: downloads::Downloads::default(),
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
            downloads::stop_download,
            downloads::discard_download,
            downloads::unfinished_downloads,
            downloads::remove_llm,
            shell::save_text_file,
            shell::save_paper_copy,
            host_bridges
        ])
        .setup(move |app| {
            // Explanations and annotation edits are kept as provenance (M6 PRV.1), from the runtime.
            tauri::async_runtime::spawn(async move { listening.listen() });
            // Papers are prepared for the map while they are read for understanding.
            if let Some(c) = connections {
                tauri::async_runtime::spawn(c.prepare_ahead());
            }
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
        .build(context())?
        .run(|app, event| {
            // A download does not go on without the app; the next one starts where it stopped.
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<AppState>().downloads.stop_all();
            }
        });
    Ok(())
}

/// The app's configuration. On Windows the window lets a touchpad's pinch through to the page, which
/// zooms the paper with it; without this `WebView2` drops the gesture. It is not in `tauri.conf.json`:
/// elsewhere Tauri answers it with a script that zooms the whole interface.
fn context() -> tauri::Context {
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(windows)]
    for window in &mut context.config_mut().app.windows {
        window.zoom_hotkeys_enabled = true;
    }
    context
}
