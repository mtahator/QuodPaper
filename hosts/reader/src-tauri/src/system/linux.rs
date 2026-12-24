//! Linux.

use std::process::Command;

use gtk::prelude::Cast;
use tauri::{Emitter, Manager};

use crate::AppState;

/// Nothing differs from `tauri.conf.json`.
pub fn configure(_config: &mut tauri::Config) {}

/// No menu bar: everything is in the window.
pub fn menu(app: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    app
}

/// Files come as arguments, not as events.
pub fn on_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}

/// The desktop's print dialog; what goes wrong after it is answered is told to the window.
pub fn print(app: &tauri::AppHandle, pdf: super::Printed) -> Result<(), String> {
    super::on_main_thread(app, move |app| {
        let window = app
            .get_webview_window("main")
            .ok_or("printing without a window")?
            .gtk_window()
            .map_err(|e| e.to_string())?;
        let (document, whole) = (app.state::<AppState>().document.clone(), pdf.path.clone());
        let app = app.clone();
        ep_os_linux::print(
            window.upcast_ref(),
            &pdf.path,
            &pdf.title,
            move |pages| document.pages_of(&whole, pages).map_err(|e| e.to_string()),
            move |why| {
                let _ = app.emit("print-failed", why);
            },
        )
    })
}

/// Programs open no console window here.
pub fn without_console(_cmd: &mut Command) {}
