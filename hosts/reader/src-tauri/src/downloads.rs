//! Model downloads the person can stop, go on with later and throw away
//! (docs/design/first-run-setup.md, "Downloads"). A stopped download keeps what it has in a
//! `.part` file beside the model's place; a model from a link of the person's own keeps the link
//! in a `.link` file until it is complete.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use ep_document::ModelSpec;
use serde_json::{Value, json};
use tauri::State;

use crate::{AppState, curl, models};

/// What a download that was stopped answers with (the window knows this word).
pub const STOPPED: &str = "stopped";

/// The downloads under way, by id.
#[derive(Default)]
pub struct Downloads {
    running: parking_lot::Mutex<HashMap<String, curl::Handle>>,
    stopped: parking_lot::Mutex<HashSet<String>>,
}

impl Downloads {
    /// A download is asked for: an earlier stop no longer counts.
    pub fn begin(&self, id: &str) {
        self.stopped.lock().remove(id);
    }

    /// `curl` runs for it now.
    pub fn runs(&self, id: &str, handle: curl::Handle) {
        // Stopped in the moment before it started.
        if self.is_stopped(id) {
            handle.kill();
        }
        self.running.lock().insert(id.into(), handle);
    }

    /// `curl` ended for it.
    pub fn ended(&self, id: &str) {
        self.running.lock().remove(id);
    }

    /// Whether the person stopped it.
    pub fn is_stopped(&self, id: &str) -> bool {
        self.stopped.lock().contains(id)
    }

    /// Stop it; what is there stays.
    pub fn stop(&self, id: &str) {
        self.stopped.lock().insert(id.into());
        if let Some(h) = self.running.lock().get(id) {
            h.kill();
        }
    }

    /// Stop all of them (the app closes).
    pub fn stop_all(&self) {
        for h in self.running.lock().values() {
            h.kill();
        }
    }
}

/// The unfinished file of `dest`.
pub fn part_of(dest: &Path) -> PathBuf {
    dest.with_extension("part")
}

/// Where the link of a model of the person's own is kept while it is not complete.
pub fn link_of(dest: &Path) -> PathBuf {
    dest.with_extension("link")
}

fn size_of(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// The part of a model of several files that is here, when it is not complete: bytes here, all bytes.
fn unfinished(files: &[ModelSpec], dir: &Path) -> Option<(u64, u64)> {
    if !files.iter().any(|f| part_of(&f.path(dir)).exists()) {
        return None;
    }
    let here = files
        .iter()
        .map(|f| {
            let whole = size_of(&f.path(dir));
            if whole > 0 {
                whole
            } else {
                size_of(&part_of(&f.path(dir)))
            }
        })
        .sum();
    Some((here, files.iter().map(|f| f.size).sum()))
}

/// Links with an unfinished file: the model's file name, its link, bytes here, all bytes (0: unknown).
fn unfinished_links(llm: &Path) -> Vec<(String, String, u64, u64)> {
    let mut out: Vec<_> = std::fs::read_dir(llm)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "link"))
        .filter_map(|p| {
            let part = p.with_extension("part");
            if !part.exists() {
                return None;
            }
            let text = std::fs::read_to_string(&p).ok()?;
            let mut lines = text.lines();
            let url = lines.next()?.to_string();
            let total = lines.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            Some((models::gguf_name(&url)?, url, size_of(&part), total))
        })
        .collect();
    out.sort();
    out
}

/// Stop a download. What is there stays, and asking for the model again goes on from there.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri commands take their arguments by value
pub fn stop_download(state: State<'_, AppState>, id: String) {
    state.downloads.stop(&id);
}

/// Throw away what an unfinished download left. A complete file is never touched.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri commands take their arguments by value
pub fn discard_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let dir = &state.models_dir;
    let mut left: Vec<PathBuf> = models::files_of(&id)
        .iter()
        .map(|f| part_of(&f.path(dir)))
        .collect();
    if let Some(name) = id.strip_prefix(models::LINK).filter(|n| plain_name(n)) {
        let dest = dir.join("llm").join(name);
        left.extend([part_of(&dest), link_of(&dest)]);
    }
    for path in left {
        remove(&path)?;
    }
    Ok(())
}

/// The downloads that were not completed, and the folder the app keeps its language models in.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri commands take their arguments by value
pub fn unfinished_downloads(state: State<'_, AppState>) -> Value {
    let dir = &state.models_dir;
    let mut list = Vec::new();
    for (id, name, files) in models::known() {
        if let Some((received, total)) = unfinished(&files, dir) {
            list.push(json!({ "id": id, "name": name, "received": received, "total": total }));
        }
    }
    let llm = dir.join("llm");
    for (name, url, received, total) in unfinished_links(&llm) {
        list.push(json!({
            "id": format!("{}{name}", models::LINK),
            "name": name,
            "url": url,
            "received": received,
            "total": total,
        }));
    }
    json!({ "folder": llm.to_string_lossy(), "unfinished": list })
}

/// A file name and nothing else: no folder, no `..`.
fn plain_name(name: &str) -> bool {
    !name.starts_with('.')
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The files of the model at `file`: itself, or every part when it is split
/// (`name-00001-of-00003.gguf`).
fn parts_of(file: &Path) -> Vec<PathBuf> {
    let split = |p: &Path| -> Option<(String, String)> {
        let stem = p.file_stem()?.to_str()?;
        let (head, all) = stem.rsplit_once("-of-")?;
        let (name, n) = head.rsplit_once('-')?;
        let digits = |s: &str| s.len() == 5 && s.bytes().all(|b| b.is_ascii_digit());
        (digits(n) && digits(all)).then(|| (name.to_owned(), all.to_owned()))
    };
    let (Some(of), Some(dir)) = (split(file), file.parent()) else {
        return vec![file.to_path_buf()];
    };
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("gguf"))
                && split(p).as_ref() == Some(&of)
        })
        .collect()
}

/// The model files to delete for `file`: only of a model directly in the app's own folder `llm`.
fn deletable(file: &Path, llm: &Path) -> Result<Vec<PathBuf>, String> {
    let gguf = file
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("gguf"));
    let own = file
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .zip(llm.canonicalize().ok())
        .is_some_and(|(a, b)| a == b);
    if !gguf || !own || !file.is_file() {
        return Err("only a model in the app's own folder can be deleted here".into());
    }
    Ok(parts_of(file))
}

/// Delete a language model from the app's own folder. A model that runs is stopped first; models
/// in folders of the person's own are never touched.
#[tauri::command]
pub async fn remove_llm(state: State<'_, AppState>, file: String) -> Result<(), String> {
    let files = deletable(Path::new(&file), &state.models_dir.join("llm"))?;
    state
        .bus
        .call(ep_bus::Envelope::new("inference.unload", Value::Null))
        .await
        .map_err(|e| e.to_string())?;
    for f in files {
        // The runtime lets go of the file a moment after it was stopped.
        let mut tries = 0;
        while let Err(e) = remove(&f) {
            tries += 1;
            if tries == 15 {
                return Err(e);
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
    Ok(())
}

/// Remove a file; one that is not there is as wanted.
fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{} could not be deleted: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, n: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![0u8; n]).unwrap();
    }

    #[test]
    fn an_unfinished_model_is_found_with_what_is_here() {
        let tmp = tempfile::tempdir().unwrap();
        let files = ep_document::group_of("latex-ocr");
        assert!(files.len() > 1);
        assert_eq!(unfinished(&files, tmp.path()), None);
        write(&files[0].path(tmp.path()), 100);
        assert_eq!(unfinished(&files, tmp.path()), None, "nothing under way");
        write(&part_of(&files[1].path(tmp.path())), 40);
        let total = files.iter().map(|f| f.size).sum();
        assert_eq!(unfinished(&files, tmp.path()), Some((140, total)));
    }

    #[test]
    fn a_link_is_kept_until_its_model_is_complete() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("My-Model.gguf");
        std::fs::write(link_of(&dest), "https://example.org/x/My-Model.gguf\n900").unwrap();
        assert_eq!(unfinished_links(tmp.path()), []);
        write(&part_of(&dest), 30);
        assert_eq!(
            unfinished_links(tmp.path()),
            [(
                "My-Model.gguf".to_string(),
                "https://example.org/x/My-Model.gguf".to_string(),
                30,
                900
            )]
        );
    }

    #[test]
    fn only_models_in_the_apps_own_folder_are_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let llm = tmp.path().join("llm");
        let (own, theirs) = (llm.join("a.gguf"), tmp.path().join("b.gguf"));
        write(&own, 1);
        write(&theirs, 1);
        write(&llm.join("notes.txt"), 1);
        assert_eq!(deletable(&own, &llm), Ok(vec![own.clone()]));
        assert!(deletable(&theirs, &llm).is_err());
        assert!(deletable(&llm.join("..").join("b.gguf"), &llm).is_err());
        assert!(deletable(&llm.join("notes.txt"), &llm).is_err());
        assert!(!plain_name("../b.gguf") && !plain_name("..") && plain_name("a-1_b.gguf"));
    }

    #[test]
    fn a_split_model_goes_as_a_whole() {
        let tmp = tempfile::tempdir().unwrap();
        for n in ["m-00001-of-00002.gguf", "m-00002-of-00002.gguf", "k.gguf"] {
            write(&tmp.path().join(n), 1);
        }
        let mut parts = parts_of(&tmp.path().join("m-00001-of-00002.gguf"));
        parts.sort();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts_of(&tmp.path().join("k.gguf")).len(), 1);
    }

    #[test]
    fn a_stop_counts_until_the_model_is_asked_for_again() {
        let d = Downloads::default();
        d.stop("a");
        assert!(d.is_stopped("a") && !d.is_stopped("b"));
        d.begin("a");
        assert!(!d.is_stopped("a"));
    }
}
