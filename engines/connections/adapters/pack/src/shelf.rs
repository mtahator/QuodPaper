//! The installed packs on disk (design §9.5, §16.5): one folder per pack under a root, opened
//! once and kept, installed from a built pack's folder after its hashes are checked.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ep_connections_contract::PackInfo;
use ep_connections_contract::pack::{PACK_FILES, PackLink, PackPage, PackParagraph};
use ep_connections_core::ports::{PackShelf, PortError, PortResult};

use crate::Pack;

/// The packs under one folder.
pub struct Library {
    root: PathBuf,
    open: Mutex<HashMap<String, Arc<Pack>>>,
}

fn port(e: impl std::fmt::Display) -> PortError {
    PortError(e.to_string())
}

fn folder_bytes(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.metadata().map_or(0, |m| m.len()))
        .sum()
}

/// A pack id that is safe as a folder name.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && !id.starts_with('.')
}

impl Library {
    /// The packs under `root` (it need not exist yet).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            open: Mutex::new(HashMap::new()),
        }
    }

    /// The folder of a pack.
    fn dir(&self, id: &str) -> PortResult<PathBuf> {
        if !safe_id(id) {
            return Err(PortError(format!("no pack {id}")));
        }
        Ok(self.root.join(id))
    }

    /// The opened pack with this id (opened and checked on first use).
    ///
    /// # Errors
    /// No such pack, or it does not open.
    pub fn pack(&self, id: &str) -> PortResult<Arc<Pack>> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(p) = open.get(id) {
            return Ok(Arc::clone(p));
        }
        let p = Arc::new(Pack::open(&self.dir(id)?).map_err(port)?);
        open.insert(id.to_owned(), Arc::clone(&p));
        Ok(p)
    }

    fn info(id: &str, p: &Pack, dir: &Path) -> PackInfo {
        PackInfo {
            id: id.to_owned(),
            name: p.manifest.name.clone(),
            version: p.manifest.version.clone(),
            pages: p.manifest.pages,
            paragraphs: p.manifest.paragraphs,
            bytes: folder_bytes(dir),
        }
    }
}

impl PackShelf for Library {
    fn packs(&self) -> PortResult<Vec<PackInfo>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(port(e)),
        };
        let mut out = Vec::new();
        for e in entries.flatten() {
            let dir = e.path();
            let Some(id) = dir.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
                continue;
            };
            if !dir.is_dir() || !safe_id(&id) {
                continue;
            }
            if let Ok(p) = self.pack(&id) {
                out.push(Self::info(&id, &p, &dir));
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    fn pages(&self, id: &str) -> PortResult<Vec<PackPage>> {
        Ok(self.pack(id)?.pages.clone())
    }

    fn links(&self, id: &str) -> PortResult<Vec<PackLink>> {
        Ok(self.pack(id)?.links.clone())
    }

    fn embedder(&self, id: &str) -> PortResult<Option<String>> {
        Ok(Some(self.pack(id)?.manifest.embedder.clone()))
    }

    fn nearest(&self, id: &str, query: &[f32], k: usize) -> PortResult<Vec<(u32, f32)>> {
        let mut all = self.nearest_all(id, &[query], k)?;
        Ok(all.pop().unwrap_or_default())
    }

    fn nearest_all(
        &self,
        id: &str,
        queries: &[&[f32]],
        k: usize,
    ) -> PortResult<Vec<Vec<(u32, f32)>>> {
        let p = self.pack(id)?;
        if let Some(q) = queries.iter().find(|q| q.len() != p.dims()) {
            return Err(PortError(format!(
                "a vector of {} for a pack of {}",
                q.len(),
                p.dims()
            )));
        }
        let small = |v: Vec<(usize, f32)>| {
            v.into_iter()
                .filter_map(|(i, s)| u32::try_from(i).ok().map(|i| (i, s)))
                .collect()
        };
        Ok(p.nearest_all(queries, k).into_iter().map(small).collect())
    }

    fn content(&self, id: &str) -> PortResult<String> {
        // The hash of every file, as checked when the pack was opened.
        let p = self.pack(id)?;
        let hashes: Vec<&str> = p.manifest.files.values().map(String::as_str).collect();
        Ok(crate::hex(
            format!("{} {}", p.manifest.embedder, hashes.join(" ")).as_bytes(),
        ))
    }

    fn paragraph(&self, id: &str, n: u32) -> PortResult<Option<PackParagraph>> {
        Ok(self.pack(id)?.paragraphs.get(n as usize).cloned())
    }

    fn install(&self, folder: &str) -> PortResult<PackInfo> {
        let from = Path::new(folder);
        let pack = Pack::open(from).map_err(port)?;
        let id = pack.manifest.id.clone();
        let dir = self.dir(&id)?;
        let tmp = self.root.join(format!(".{id}.installing"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(port)?;
        let copy = || -> std::io::Result<()> {
            for name in PACK_FILES.iter().copied().chain(["manifest.toml"]) {
                fs::copy(from.join(name), tmp.join(name))?;
            }
            Ok(())
        };
        if let Err(e) = copy() {
            let _ = fs::remove_dir_all(&tmp);
            return Err(port(e));
        }
        // What was copied must open as well (a disk error is not taken for a pack).
        if let Err(e) = Pack::open(&tmp) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(port(e));
        }
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        let _ = fs::remove_dir_all(&dir);
        fs::rename(&tmp, &dir).map_err(port)?;
        let p = self.pack(&id)?;
        Ok(Self::info(&id, &p, &dir))
    }

    fn remove(&self, id: &str) -> PortResult<()> {
        let dir = self.dir(id)?;
        if !dir.join("manifest.toml").is_file() {
            return Err(PortError(format!("no pack {id}")));
        }
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        fs::remove_dir_all(&dir).map_err(port)
    }
}
