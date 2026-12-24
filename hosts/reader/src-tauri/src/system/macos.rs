//! macOS (docs/design/macos-2026-12-24.md §5).

use std::process::Command;

use tauri::menu::{AboutMetadata, MenuBuilder, SubmenuBuilder};

/// Nothing differs from `tauri.conf.json`.
pub fn configure(_config: &mut tauri::Config) {}

/// The menu bar. Edit is what makes ⌘C, ⌘V and ⌘Z work in text fields. There is no Close Window:
/// ⌘W closes a paper's tab.
pub fn menu(app: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    app.menu(|app| {
        let about = AboutMetadata {
            version: Some(app.package_info().version.to_string()),
            ..AboutMetadata::default()
        };
        let product = SubmenuBuilder::new(app, ep_config::PRODUCT)
            .about(Some(about))
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        let edit = SubmenuBuilder::new(app, "Edit")
            .undo()
            .redo()
            .separator()
            .cut()
            .copy()
            .paste()
            .select_all()
            .build()?;
        let window = SubmenuBuilder::new(app, "Window")
            .minimize()
            .maximize()
            .separator()
            .fullscreen()
            .build()?;
        MenuBuilder::new(app)
            .items(&[&product, &edit, &window])
            .build()
    })
}

/// PDFs opened from Finder come as an event, also the ones that start the app.
pub fn on_event(app: &tauri::AppHandle, event: &tauri::RunEvent) {
    if let tauri::RunEvent::Opened { urls } = event {
        let files = urls
            .iter()
            .filter_map(|u| u.to_file_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        crate::shell::open_files(app, files);
    }
}

/// Programs open no console window here.
pub fn without_console(_cmd: &mut Command) {}
