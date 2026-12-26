//! Windows.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tauri::webview::PageLoadEvent;
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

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

/// The web view's own print dialog, over a window that holds the PDF: it shows the pages and sends the
/// PDF itself. The window goes away with the dialog. It is in no capability, so nothing in it reaches
/// the app.
pub fn print(app: &tauri::AppHandle, pdf: super::Printed) -> Result<(), String> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let main = app
        .get_webview_window("main")
        .ok_or("printing without a window")?;
    let url = format!("http://ep.localhost/print/{}", pdf.hash)
        .parse()
        .map_err(|_| "not an address")?;
    let label = format!("print-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let mut window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(pdf.title)
        .inner_size(1000.0, 760.0)
        .on_page_load(|window, load| {
            if load.event() == PageLoadEvent::Finished {
                let _ = window.eval("window.print()");
                tauri::async_runtime::spawn(until_closed(window));
            }
        })
        .parent(&main)
        .map_err(|e| e.to_string())?;
    if let (Ok(at), Ok(size), Ok(scale)) = (
        main.inner_position(),
        main.inner_size(),
        main.scale_factor(),
    ) {
        let (at, size) = (at.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
        let (w, h) = (
            (size.width - 80.0).max(640.0),
            (size.height - 80.0).max(480.0),
        );
        window = window.inner_size(w, h).position(
            at.x + (size.width - w) / 2.0,
            at.y + (size.height - h) / 2.0,
        );
    }
    let window = window.build().map_err(|e| e.to_string())?;
    let closing = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            put_away(closing.clone());
        }
    });
    Ok(())
}

/// Put the print window away when its dialog has closed. The web view tells nobody, but the dialog is a
/// second page inside the window while it is open. Where it never shows, the PDF stays for the person.
async fn until_closed(window: WebviewWindow) {
    let pages = || {
        window.hwnd().map_or(0, |w| {
            ep_os_windows::windows_in(w.0 as isize, "Chrome_RenderWidgetHostHWND")
        })
    };
    let mut seen = false;
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if pages() > 1 {
            seen = true;
            break;
        }
    }
    while seen && pages() > 1 {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if seen {
        put_away(window);
    }
}

/// Hide the print window now and end it later: the job may still be on its way to the printer.
fn put_away(window: WebviewWindow) {
    let _ = window.hide();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_mins(10)).await;
        let _ = window.destroy();
    });
}

/// A helper program without a console window of its own (`CREATE_NO_WINDOW`).
pub fn without_console(cmd: &mut Command) {
    cmd.creation_flags(0x0800_0000);
}

/// What replaces this installation with `version`: the setup, when a setup installed it.
pub fn package(version: &str) -> Option<String> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let installed = folder.join("uninstall.exe").exists();
    installed.then(|| format!("QuodPaper_{version}_x64-setup.exe"))
}

/// Run the setup over this installation: it shows only its progress, asks nothing, keeps the library
/// and the shortcuts, and starts the app again. This app makes room for it.
pub fn install(app: &tauri::AppHandle, setup: &Path) -> Result<(), String> {
    Command::new(setup)
        .args(["/P", "/R", "/UPDATE"])
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}
