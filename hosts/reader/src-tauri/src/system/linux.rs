//! Linux.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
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

/// The file of an `AppImage` that is running, in a folder this user may change.
fn image() -> Option<PathBuf> {
    let image = PathBuf::from(std::env::var_os("APPIMAGE")?);
    (image.is_file() && super::may_change(image.parent()?)).then_some(image)
}

/// What replaces this installation with `version`: an `AppImage` replaces itself. A `.deb` is the
/// system's to change.
pub fn package(version: &str) -> Option<String> {
    image().map(|_| format!("QuodPaper_{version}_amd64.AppImage"))
}

/// Put the new image in the place of the running one, under its name, and start it.
pub fn install(app: &tauri::AppHandle, new: &Path) -> Result<(), String> {
    let image = image().ok_or("not an AppImage that can be replaced")?;
    replace(&image, new).map_err(|e| e.to_string())?;
    app.request_restart();
    Ok(())
}

/// The running program keeps the old file: the new one takes its name in one step.
fn replace(image: &Path, new: &Path) -> std::io::Result<()> {
    let beside = image.with_extension("new");
    let done = std::fs::copy(new, &beside)
        .and_then(|_| std::fs::set_permissions(&beside, Permissions::from_mode(0o755)))
        .and_then(|()| std::fs::rename(&beside, image));
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_image_takes_the_place_of_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let (image, new) = (dir.path().join("QuodPaper.AppImage"), dir.path().join("n"));
        std::fs::write(&image, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        replace(&image, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new");
        let mode = std::fs::metadata(&image).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        // What cannot be read leaves the old one, and nothing beside it.
        assert!(replace(&image, &dir.path().join("missing")).is_err());
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new");
        assert!(!image.with_extension("new").exists());
    }
}
