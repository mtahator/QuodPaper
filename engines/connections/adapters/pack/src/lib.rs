//! Knowledge pack folders (design §9.1, §9.8): written by the pack builder, read by the engine.
//!
//! The manifest is written last and holds the SHA-256 of every other file, so a pack whose
//! manifest exists is complete, and a changed byte is found when the pack is opened. Vectors are
//! stored at unit length as f16 (ADR-008), so a dot product is the cosine, and the nearest
//! paragraphs are found by an exact scan.
#![deny(missing_docs)]

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use ep_connections_contract::pack::{
    PACK_FILES, PACK_FORMAT, PackFormula, PackLink, PackManifest, PackPage, PackParagraph,
};
use half::f16;
use half::slice::HalfFloatSliceExt as _;
use sha2::{Digest, Sha256};

/// Why a pack could not be written or opened.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// Reading or writing a file failed.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The error.
        source: std::io::Error,
    },
    /// A file does not hold what the format says.
    #[error("{0}")]
    Format(String),
    /// A file's hash is not the one in the manifest.
    #[error("{0}: its SHA-256 is not the manifest's")]
    Hash(String),
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> PackError + '_ {
    move |source| PackError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// What goes into a pack besides its manifest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PackContent {
    /// Pages.
    pub pages: Vec<PackPage>,
    /// Paragraphs, in vector order.
    pub paragraphs: Vec<PackParagraph>,
    /// One vector per paragraph, each `dims` long, one after the other.
    pub vectors: Vec<f32>,
    /// Formulas.
    pub formulas: Vec<PackFormula>,
    /// Links.
    pub links: Vec<PackLink>,
}

fn lines<T: serde::Serialize>(items: &[T]) -> Result<Vec<u8>, PackError> {
    let mut out = Vec::new();
    for item in items {
        serde_json::to_writer(&mut out, item).map_err(|e| PackError::Format(e.to_string()))?;
        out.push(b'\n');
    }
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Write `content` as a pack in `dir`. The counts, the format, the files' hashes and the
/// vector length come from `content`; the rest of `manifest` is kept. Vectors are scaled to
/// unit length. The manifest is written last.
///
/// # Errors
/// The content does not hang together (vectors, page indices), or a file cannot be written.
pub fn write(
    dir: &Path,
    manifest: PackManifest,
    content: &PackContent,
) -> Result<PackManifest, PackError> {
    let dims = usize::try_from(manifest.dims).unwrap_or(0);
    if dims == 0 || content.vectors.len() != content.paragraphs.len() * dims {
        return Err(PackError::Format(format!(
            "{} vector values for {} paragraphs of {dims} dimensions",
            content.vectors.len(),
            content.paragraphs.len()
        )));
    }
    let pages = content.pages.len();
    let page_ok = |p: u32| usize::try_from(p).is_ok_and(|p| p < pages);
    if !content.paragraphs.iter().all(|p| page_ok(p.page))
        || !content.formulas.iter().all(|f| page_ok(f.page))
        || !content
            .links
            .iter()
            .all(|l| page_ok(l.from) && l.to_page.is_none_or(page_ok))
    {
        return Err(PackError::Format(
            "a record names a page the pack does not have".into(),
        ));
    }
    let mut vectors = Vec::with_capacity(content.vectors.len() * 2);
    for v in content.vectors.chunks(dims) {
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        let scale = if norm > 0.0 { 1.0 / norm } else { 0.0 };
        for x in v {
            vectors.extend_from_slice(&f16::from_f32(x * scale).to_le_bytes());
        }
    }
    let files: [(&str, Vec<u8>); 5] = [
        (PACK_FILES[0], lines(&content.pages)?),
        (PACK_FILES[1], lines(&content.paragraphs)?),
        (PACK_FILES[2], vectors),
        (PACK_FILES[3], lines(&content.formulas)?),
        (PACK_FILES[4], lines(&content.links)?),
    ];
    fs::create_dir_all(dir).map_err(io(dir))?;
    let manifest_path = dir.join("manifest.toml");
    // An old manifest would vouch for half-written files.
    match fs::remove_file(&manifest_path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&manifest_path)(e)),
        _ => {}
    }
    let mut m = manifest;
    m.format = PACK_FORMAT;
    m.pages = pages as u64;
    m.paragraphs = content.paragraphs.len() as u64;
    m.formulas = content.formulas.len() as u64;
    m.links = content.links.len() as u64;
    m.files.clear();
    for (name, bytes) in &files {
        let path = dir.join(name);
        fs::write(&path, bytes).map_err(io(&path))?;
        m.files.insert((*name).to_owned(), hex(bytes));
    }
    let text = toml::to_string_pretty(&m).map_err(|e| PackError::Format(e.to_string()))?;
    let tmp = dir.join("manifest.toml.partial");
    let mut f = fs::File::create(&tmp).map_err(io(&tmp))?;
    f.write_all(text.as_bytes()).map_err(io(&tmp))?;
    f.sync_all().map_err(io(&tmp))?;
    drop(f);
    fs::rename(&tmp, &manifest_path).map_err(io(&manifest_path))?;
    Ok(m)
}

/// An opened pack: every file read and checked against the manifest.
#[derive(Debug, Clone)]
pub struct Pack {
    /// The manifest.
    pub manifest: PackManifest,
    /// Pages.
    pub pages: Vec<PackPage>,
    /// Paragraphs, in vector order.
    pub paragraphs: Vec<PackParagraph>,
    /// Formulas.
    pub formulas: Vec<PackFormula>,
    /// Links.
    pub links: Vec<PackLink>,
    vectors: Vec<f16>,
    dims: usize,
}

fn read_lines<T: serde::de::DeserializeOwned>(
    name: &str,
    bytes: &[u8],
) -> Result<Vec<T>, PackError> {
    bytes
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .enumerate()
        .map(|(i, l)| {
            serde_json::from_slice(l)
                .map_err(|e| PackError::Format(format!("{name} line {}: {e}", i + 1)))
        })
        .collect()
}

impl Pack {
    /// Open the pack in `dir`.
    ///
    /// # Errors
    /// A file is missing or unreadable, a hash differs from the manifest's, the format is newer
    /// than this reader, or the counts do not match.
    pub fn open(dir: &Path) -> Result<Self, PackError> {
        let path = dir.join("manifest.toml");
        let text = fs::read_to_string(&path).map_err(io(&path))?;
        let manifest: PackManifest =
            toml::from_str(&text).map_err(|e| PackError::Format(format!("manifest.toml: {e}")))?;
        if manifest.format != PACK_FORMAT {
            return Err(PackError::Format(format!(
                "pack format {} (this reader knows {PACK_FORMAT})",
                manifest.format
            )));
        }
        let mut bytes = Vec::with_capacity(PACK_FILES.len());
        for name in PACK_FILES {
            let path = dir.join(name);
            let b = fs::read(&path).map_err(io(&path))?;
            if manifest.files.get(name) != Some(&hex(&b)) {
                return Err(PackError::Hash(name.to_owned()));
            }
            bytes.push(b);
        }
        let dims = usize::try_from(manifest.dims).unwrap_or(0);
        let vectors: Vec<f16> = bytes[2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f16::from_le_bytes(*b))
            .collect();
        let pack = Self {
            pages: read_lines(PACK_FILES[0], &bytes[0])?,
            paragraphs: read_lines(PACK_FILES[1], &bytes[1])?,
            formulas: read_lines(PACK_FILES[3], &bytes[3])?,
            links: read_lines(PACK_FILES[4], &bytes[4])?,
            manifest,
            vectors,
            dims,
        };
        let counts = [
            (pack.pages.len(), pack.manifest.pages),
            (pack.paragraphs.len(), pack.manifest.paragraphs),
            (pack.formulas.len(), pack.manifest.formulas),
            (pack.links.len(), pack.manifest.links),
        ];
        if dims == 0
            || pack.vectors.len() != pack.paragraphs.len() * dims
            || counts.iter().any(|(n, m)| *n as u64 != *m)
        {
            return Err(PackError::Format(
                "the counts are not the manifest's".into(),
            ));
        }
        Ok(pack)
    }

    /// Vector length.
    #[must_use]
    pub fn dims(&self) -> usize {
        self.dims
    }

    /// The vector of paragraph `i`, as stored (unit length, f16 precision).
    #[must_use]
    pub fn vector(&self, i: usize) -> Option<Vec<f32>> {
        self.vectors
            .get(i * self.dims..(i + 1) * self.dims)
            .map(|v| v.iter().map(|x| x.to_f32()).collect())
    }

    /// The `k` paragraphs nearest to `query` (cosine; `query` need not be unit length), nearest
    /// first, as (paragraph index, score). A query of the wrong length finds nothing.
    #[must_use]
    pub fn nearest(&self, query: &[f32], k: usize) -> Vec<(usize, f32)> {
        self.nearest_all(&[query], k).pop().unwrap_or_default()
    }

    /// [`Self::nearest`] for several queries at once, in their order: the vectors, which are
    /// far more than fit in the processor's cache, are read once for all of them.
    #[must_use]
    pub fn nearest_all(&self, queries: &[&[f32]], k: usize) -> Vec<Vec<(usize, f32)>> {
        let mut best: Vec<Vec<(usize, f32)>> = vec![Vec::new(); queries.len()];
        let asked: Vec<(usize, f32)> = queries
            .iter()
            .enumerate()
            .filter(|(_, q)| q.len() == self.dims && k > 0)
            .map(|(at, q)| (at, q.iter().map(|x| x * x).sum::<f32>().sqrt()))
            .filter(|(_, norm)| *norm != 0.0)
            .collect();
        if asked.is_empty() {
            return best;
        }
        // The queries side by side: all of them take a step together, each in its own order.
        let steps: Vec<f32> = (0..self.dims)
            .flat_map(|d| asked.iter().map(move |(at, _)| queries[*at][d]))
            .collect();
        let mut row = vec![0.0_f32; self.dims];
        let mut sums = vec![0.0_f32; asked.len()];
        for (i, v) in self.vectors.chunks_exact(self.dims).enumerate() {
            v.convert_to_f32_slice(&mut row);
            sums.fill(-0.0); // where a sum of floats starts
            for (a, step) in row.iter().zip(steps.chunks_exact(asked.len())) {
                for (sum, b) in sums.iter_mut().zip(step) {
                    *sum += a * b;
                }
            }
            for ((at, norm), sum) in asked.iter().zip(&sums) {
                keep_best(&mut best[*at], (i, sum / norm), k);
            }
        }
        best
    }
}

/// Put `new` in its place among the `k` best, which are in order; of equal ones the first stays
/// first.
fn keep_best(best: &mut Vec<(usize, f32)>, new: (usize, f32), k: usize) {
    if best.len() == k && best.last().is_some_and(|l| new.1.total_cmp(&l.1).is_le()) {
        return;
    }
    let at = best.partition_point(|b| b.1.total_cmp(&new.1).is_ge());
    best.insert(at, new);
    best.truncate(k);
}

pub mod shelf;
pub use shelf::Library;

#[cfg(test)]
mod tests;
