//! Windows.

use std::os::windows::process::CommandExt;
use std::process::Command;

/// The window lets a touchpad's pinch through to the page, which zooms the paper with it; without
/// this `WebView2` drops the gesture. It is not in `tauri.conf.json`: elsewhere Tauri answers it with
/// a script that zooms the whole interface.
pub fn configure(config: &mut tauri::Config) {
    for window in &mut config.app.windows {
        window.zoom_hotkeys_enabled = true;
    }
}

/// No menu bar: everything is in the window.
pub fn menu(app: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    app
}

/// Files come as arguments, not as events.
pub fn on_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}

/// A helper program without a console window of its own (`CREATE_NO_WINDOW`).
pub fn without_console(cmd: &mut Command) {
    cmd.creation_flags(0x0800_0000);
}
