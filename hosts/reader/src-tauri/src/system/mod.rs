//! What the window needs of one system only. A file for each system, with the same functions; the
//! rest of the host is the same on all three (ADR-002). The ports of the engines are picked in
//! `ep_app::system`.

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod this;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod this;
#[cfg(windows)]
#[path = "windows.rs"]
mod this;

pub use this::{configure, install, menu, on_event, package, print, without_console};

/// A PDF for the system's print dialog.
pub struct Printed {
    /// Where it is.
    #[cfg_attr(windows, allow(dead_code))]
    pub path: std::path::PathBuf,
    /// Its name for the web view (`/print/<hash>`).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub hash: ep_types::Hash,
    /// What the dialog and the printer's queue call it.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub title: String,
}

/// Do something of the interface on the main thread, and hear how it went.
#[cfg(not(windows))]
fn on_main_thread(
    app: &tauri::AppHandle,
    f: impl FnOnce(&tauri::AppHandle) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let (tell, hear) = std::sync::mpsc::channel();
    let on = app.clone();
    app.run_on_main_thread(move || {
        let _ = tell.send(f(&on));
    })
    .map_err(|e| e.to_string())?;
    hear.recv().map_err(|e| e.to_string())?
}

/// Whether this user may add and remove files in `folder`.
#[cfg(not(windows))]
fn may_change(folder: &std::path::Path) -> bool {
    let probe = folder.join(format!(".quodpaper-{}", std::process::id()));
    let may = std::fs::write(&probe, "").is_ok();
    let _ = std::fs::remove_file(&probe);
    may
}
