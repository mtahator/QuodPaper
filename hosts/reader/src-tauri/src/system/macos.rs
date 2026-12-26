//! macOS (docs/design/macos-2026-12-24.md §5).

use std::path::{Path, PathBuf};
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

/// The system's print dialog, with the pages in it.
pub fn print(app: &tauri::AppHandle, pdf: super::Printed) -> Result<(), String> {
    super::on_main_thread(app, move |_| {
        ep_os_macos::print(&pdf.path).map_err(|e| e.to_string())
    })
}

/// Programs open no console window here.
pub fn without_console(_cmd: &mut Command) {}

/// The app's bundle, when it stands in a folder this user may change: not on the disk image it came
/// on, and not where macOS runs an app it does not trust yet.
fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe
        .ancestors()
        .find(|p| p.extension() == Some("app".as_ref()))?;
    let away = app.starts_with("/Volumes") || app.iter().any(|p| p == "AppTranslocation");
    (!away && super::may_change(app.parent()?)).then(|| app.to_path_buf())
}

/// What replaces this installation with `version`: the disk image, its app put where this one is.
pub fn package(version: &str) -> Option<String> {
    bundle().map(|_| format!("QuodPaper_{version}_aarch64.dmg"))
}

/// Put the app of the disk image in the place of this one and start it.
pub fn install(app: &tauri::AppHandle, image: &Path) -> Result<(), String> {
    let bundle = bundle().ok_or("the app stands where it cannot be replaced")?;
    let mount = image.with_extension("mount");
    std::fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    let mut attach = Command::new("/usr/bin/hdiutil");
    attach.args(["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"]);
    ran(attach.arg(&mount).arg(image))?;
    let done = replace(&bundle, &mount.join("QuodPaper.app"));
    let mut detach = Command::new("/usr/bin/hdiutil");
    let _ = ran(detach.args(["detach", "-quiet", "-force"]).arg(&mount));
    done?;
    app.request_restart();
    Ok(())
}

/// The new app is copied beside the old one first, so that the change itself is two renames; when the
/// second does not work, the old one comes back.
fn replace(bundle: &Path, new: &Path) -> Result<(), String> {
    let (beside, old) = (
        bundle.with_extension("new"),
        bundle.with_extension("before"),
    );
    let clean = || {
        let _ = std::fs::remove_dir_all(&beside);
        let _ = std::fs::remove_dir_all(&old);
    };
    clean();
    let copied = ran(Command::new("/usr/bin/ditto").arg(new).arg(&beside));
    let done = copied.and_then(|()| {
        std::fs::rename(bundle, &old).map_err(|e| e.to_string())?;
        std::fs::rename(&beside, bundle).map_err(|e| {
            let _ = std::fs::rename(&old, bundle);
            e.to_string()
        })
    });
    // The old one goes only when an app stands in its place.
    if bundle.exists() {
        clean();
    }
    done
}

/// Run a program of the system, and hear why it did not work.
fn ran(cmd: &mut Command) -> Result<(), String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_app_takes_the_place_of_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let app = |name: &str, says: &str| {
            let app = dir.path().join(name);
            std::fs::create_dir_all(app.join("Contents")).unwrap();
            std::fs::write(app.join("Contents/version"), says).unwrap();
            app
        };
        let (bundle, new) = (app("QuodPaper.app", "old"), app("Image.app", "new"));
        let says = || std::fs::read_to_string(bundle.join("Contents/version")).unwrap();
        replace(&bundle, &new).unwrap();
        assert_eq!(says(), "new");
        // What cannot be copied leaves the app as it is, and nothing beside it.
        assert!(replace(&bundle, &dir.path().join("missing.app")).is_err());
        assert_eq!(says(), "new");
        assert!(
            !bundle.with_extension("new").exists() && !bundle.with_extension("before").exists()
        );
    }
}
