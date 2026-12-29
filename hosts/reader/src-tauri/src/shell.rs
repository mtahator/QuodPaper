//! Window commands that hand things to the operating system (P1.M2.VW.6, P1.M2.SH.2, P1.M2.SH.5):
//! open a link in the browser, open a paper with the user's usual app, the print dialog, and PDFs given
//! to the app on the command line or by a second launch (double-click in Explorer).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{Bus, Envelope};
use ep_inference::RequestPurpose;
use ep_text::{ids, pmc, webpage};
use ep_types::Hash;
use serde::Serialize;
use serde_json::Value;
use tauri::{Emitter, Manager, State};

use crate::{AppState, curl, system};

/// PDF files among command-line arguments (the first argument is the program).
pub fn pdf_args(args: &[String]) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|a| {
            Path::new(a)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                && Path::new(a).is_file()
        })
        .cloned()
        .collect()
}

fn paper_path(state: &AppState, hash: &str) -> Result<PathBuf, String> {
    let hash: Hash = hash.parse().map_err(|_| "not a file hash".to_string())?;
    state
        .workspace
        .blob_path(&hash)
        .ok_or_else(|| "the paper is not in the open library".to_string())
}

/// Open a web or mail address in the user's browser or mail app (`http`, `https`, `mailto`).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes managed state by value
pub fn open_external(state: State<'_, AppState>, url: String) -> Result<(), String> {
    if !ep_os::is_safe_url(&url) {
        return Err(format!(
            "not opened: only http, https and mailto links are allowed ({url})"
        ));
    }
    state.shell.open_url(&url).map_err(|e| e.to_string())
}

/// Open the paper's managed copy in the user's usual PDF app.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub fn open_paper_externally(state: State<'_, AppState>, hash: String) -> Result<(), String> {
    state
        .shell
        .open_path(&paper_path(&state, &hash)?)
        .map_err(|e| e.to_string())
}

/// Show the system's print dialog for a paper, or for a copy of it made by `document.print_copy`.
#[tauri::command]
pub async fn print_paper(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    hash: String,
    title: String,
) -> Result<(), String> {
    let hash: Hash = hash.parse().map_err(|_| "not a file hash".to_string())?;
    let path = state
        .document
        .render_path(&hash)
        .or_else(|| state.workspace.blob_path(&hash))
        .ok_or_else(|| "the paper is not in the open library".to_string())?;
    system::print(&app, system::Printed { path, hash, title })
}

/// PDFs waiting to be opened (given at start-up). The window takes them once, when it already
/// listens for `open-files`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub fn take_pending_files(state: State<'_, AppState>) -> Vec<String> {
    state.pending.lock().take().unwrap_or_default()
}

/// Open PDFs in the window: they wait for it at start-up, and go to it later.
pub fn open_files(app: &tauri::AppHandle, files: Vec<String>) {
    if files.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    if let Some(waiting) = &mut *state.pending.lock() {
        waiting.extend(files);
        return;
    }
    let _ = app.emit("open-files", files);
}

/// A second launch (e.g. double-clicking a PDF while the app runs): bring the window forward
/// and pass its PDFs to the window.
pub fn on_second_instance(app: &tauri::AppHandle, args: &[String]) {
    let files = pdf_args(args);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    open_files(app, files);
}

/// Where downloads wait until they are added to the library (emptied at start-up).
pub fn downloads_dir() -> PathBuf {
    std::env::temp_dir().join("quodpaper-downloads")
}

/// Why nothing was downloaded: `kind` is what the window has words for.
#[derive(Debug, Serialize)]
pub struct NoDownload {
    /// `air_gapped`, `bad_address`, `not_pdf`, `refused`, `missing`, `no_answer`, `too_large` or `failed`.
    kind: &'static str,
    /// The same with its details.
    message: String,
}

impl NoDownload {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// From how `curl` ended.
    pub fn from_curl(out: &std::process::Output) -> Self {
        let kind = match (curl::status(&out.stdout), out.status.code()) {
            (_, Some(63)) => "too_large",
            (_, Some(28)) | (0, _) => "no_answer",
            (401 | 402 | 403 | 429, _) => "refused",
            (404 | 410, _) => "missing",
            _ => "failed",
        };
        Self::new(kind, curl::why(out))
    }
}

impl From<String> for NoDownload {
    fn from(why: String) -> Self {
        Self::new("failed", why)
    }
}

/// Most of a page that is read for the PDF it names.
const PAGE: u64 = 4 << 20;

/// Download a PDF from a web address the user gave (P1.M2.SH.7) with the system `curl`
/// (http and https only, at most 200 MB, 2 minutes). An address of a paper's page leads to the
/// PDF that page names. Returns the downloaded file's path; the window then adds it to the library
/// with the address kept as its source. While the app is air-gapped nothing is asked.
#[tauri::command]
pub async fn download_pdf(state: State<'_, AppState>, url: String) -> Result<String, NoDownload> {
    let bus = state.bus.clone();
    if air_gapped(&bus).await {
        return Err(NoDownload::new(
            "air_gapped",
            "the app is air-gapped: nothing is downloaded",
        ));
    }
    tauri::async_runtime::spawn_blocking(move || pdf_from(&bus, url.trim(), "=https,http"))
        .await
        .map_err(|e| e.to_string())?
        .map(|file| file.display().to_string())
}

/// The person keeps the whole app off the network. Not known counts as yes.
pub async fn air_gapped(bus: &Bus) -> bool {
    bus.call(Envelope::new("knowledge.network_setting", Value::Null))
        .await
        .ok()
        .and_then(|v| v.get("air_gapped").and_then(Value::as_bool))
        .unwrap_or(true)
}

fn pdf_from(bus: &Arc<Bus>, url: &str, protocols: &str) -> Result<PathBuf, NoDownload> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://"))
        || url.contains(char::is_whitespace)
    {
        return Err(NoDownload::new(
            "bad_address",
            "only http and https addresses can be opened",
        ));
    }
    let first = match pmc::id_of(url) {
        // Its website gives papers to browsers alone; programs have a store of their own.
        Some(id) => stored(bus, &id, protocols)?,
        None => ids::arxiv_pdf(url).unwrap_or_else(|| url.to_string()),
    };
    let file = download(bus, &first, protocols)?;
    if webpage::is_pdf(&beginning(&file, 1024)) {
        return Ok(file);
    }
    let page = beginning(&file, PAGE);
    let _ = std::fs::remove_file(&file);
    let not_pdf = || NoDownload::new("not_pdf", "the address leads to a page, not to a PDF");
    let named = webpage::pdf_of(&String::from_utf8_lossy(&page), &first).ok_or_else(not_pdf)?;
    let file = download(bus, &named, protocols)?;
    if webpage::is_pdf(&beginning(&file, 1024)) {
        return Ok(file);
    }
    let _ = std::fs::remove_file(&file);
    Err(not_pdf())
}

/// The address of a paper's PDF in the store of PubMed Central.
fn stored(bus: &Arc<Bus>, id: &str, protocols: &str) -> Result<String, NoDownload> {
    let file = download(bus, &pmc::list(id), protocols)?;
    let list = beginning(&file, PAGE);
    let _ = std::fs::remove_file(&file);
    pmc::pdf(&String::from_utf8_lossy(&list), id).ok_or_else(|| {
        NoDownload::new(
            "refused",
            "PubMed Central gives this paper to browsers alone",
        )
    })
}

/// The first `most` bytes of a file.
fn beginning(file: &Path, most: u64) -> Vec<u8> {
    let mut out = vec![];
    if let Ok(f) = std::fs::File::open(file) {
        let _ = f.take(most).read_to_end(&mut out);
    }
    out
}

/// Download `url` to a new file of the downloads folder.
fn download(bus: &Arc<Bus>, url: &str, protocols: &str) -> Result<PathBuf, NoDownload> {
    let dir = downloads_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.pdf", uuid::Uuid::new_v4()));
    let out = curl::start(
        bus.clone(),
        RequestPurpose::Download,
        protocols,
        url,
        |cmd| {
            cmd.args([
                "--max-filesize",
                "209715200",
                "--max-time",
                "120",
                "--output",
            ])
            .arg(&file);
        },
    )?
    .finish()?;
    if out.status.success() {
        Ok(file)
    } else {
        let _ = std::fs::remove_file(&file);
        Err(NoDownload::from_curl(&out))
    }
}

/// Remove downloads left from an earlier run.
pub fn clean_downloads() {
    if let Ok(entries) = std::fs::read_dir(downloads_dir()) {
        for e in entries.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Write text the user chose to save (a table as CSV, notes as Markdown, references as BibTeX,
/// RIS, CSL-JSON or `EndNote` XML) to the path they picked
/// in the save dialog. Only text formats are written.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes command arguments by value
pub fn save_text_file(path: String, contents: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(
        ext.as_deref(),
        Some("csv" | "md" | "txt" | "bib" | "typ" | "ris" | "json" | "xml")
    ) {
        return Err(
            "only .csv, .md, .txt, .bib, .typ, .ris, .json and .xml files can be saved here".into(),
        );
    }
    std::fs::write(p, contents).map_err(|e| e.to_string())
}

/// Save a copy of a stored PDF (a paper with its annotations written in, P1.M7.PUB.2) to the path
/// the user picked in the save dialog. Only `.pdf` files are written; the paper is not changed.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes command arguments by value
pub fn save_paper_copy(
    state: State<'_, AppState>,
    hash: String,
    path: String,
) -> Result<(), String> {
    let to = Path::new(&path);
    if !to
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return Err("only .pdf files can be saved here".into());
    }
    let from = paper_path(&state, &hash)?;
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;

    use super::*;

    /// A web server of this computer: `/paper` is a page that names `/file`, a PDF.
    fn site() -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut ask = [0; 2048];
                let n = c.read(&mut ask).unwrap_or(0);
                let ask = String::from_utf8_lossy(&ask[..n]).to_string();
                let (status, body) = match ask.split(' ').nth(1).unwrap_or_default() {
                    "/file" => ("200 OK", "%PDF-1.4 a paper"),
                    "/paper" => (
                        "200 OK",
                        "<html><meta name=\"citation_pdf_url\" content=\"/file\"></html>",
                    ),
                    "/login" => (
                        "200 OK",
                        "<html><meta name=\"citation_pdf_url\" content=\"/plain\"></html>",
                    ),
                    "/plain" => ("200 OK", "<html>A page</html>"),
                    "/closed" => ("403 Forbidden", ""),
                    _ => ("404 Not Found", ""),
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        at
    }

    #[test]
    fn not_knowing_whether_the_app_is_air_gapped_counts_as_yes() {
        let bus = Bus::default();
        assert!(tauri::async_runtime::block_on(air_gapped(&bus)));
    }

    #[test]
    fn a_paper_s_page_leads_to_its_pdf_and_a_failure_says_which() {
        let bus = Arc::new(Bus::default());
        let site = site();
        let from = |path: &str| pdf_from(&bus, &format!("{site}{path}"), "=http");
        if from("/file").is_err_and(|e| e.kind == "failed") {
            return; // no curl here
        }
        for good in ["/file", "/paper"] {
            let file = from(good).unwrap();
            assert_eq!(std::fs::read(&file).unwrap(), b"%PDF-1.4 a paper", "{good}");
            std::fs::remove_file(file).unwrap();
        }
        for (path, kind) in [
            ("/plain", "not_pdf"),
            ("/login", "not_pdf"),
            ("/closed", "refused"),
            ("/gone", "missing"),
        ] {
            assert_eq!(from(path).unwrap_err().kind, kind, "{path}");
        }
        let bad = |url: &str| pdf_from(&bus, url, "=http").unwrap_err().kind;
        assert_eq!(bad("file:///c:/a.pdf"), "bad_address");
        assert_eq!(bad("https://a b"), "bad_address");
        assert_eq!(bad("http://127.0.0.1:9/a.pdf"), "no_answer");
    }
}
