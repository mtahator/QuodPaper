//! Linux.

use std::process::Command;

/// Nothing differs from `tauri.conf.json`.
pub fn configure(_config: &mut tauri::Config) {}

/// No menu bar: everything is in the window.
pub fn menu(app: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    app
}

/// Files come as arguments, not as events.
pub fn on_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}

/// Programs open no console window here.
pub fn without_console(_cmd: &mut Command) {}
