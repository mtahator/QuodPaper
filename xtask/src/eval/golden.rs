//! The golden sets under `fixtures/golden/`: one way to read them.

use std::path::Path;

use anyhow::Context as _;
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// A TOML file of the repository.
pub fn read<T: DeserializeOwned>(root: &Path, file: &str) -> anyhow::Result<T> {
    let text = std::fs::read_to_string(root.join(file)).with_context(|| file.to_string())?;
    toml::from_str(&text).with_context(|| file.to_string())
}

/// Every TOML file of a folder of the repository, in the order of their names.
pub fn read_all<T: DeserializeOwned>(root: &Path, folder: &str) -> anyhow::Result<Vec<T>> {
    let mut files: Vec<String> = std::fs::read_dir(root.join(folder))
        .with_context(|| folder.to_string())?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| Path::new(n).extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|f| read(root, &format!("{folder}/{f}")))
        .collect()
}

/// The `paper = "…"` of each golden case or file, each paper once.
#[derive(Deserialize)]
pub struct Papers {
    #[serde(default)]
    pub paper: Option<String>,
    #[serde(default)]
    pub case: Vec<Case>,
}

/// One case that names its paper.
#[derive(Deserialize)]
pub struct Case {
    pub paper: String,
}

impl Papers {
    pub fn names(self) -> impl Iterator<Item = String> {
        self.paper
            .into_iter()
            .chain(self.case.into_iter().map(|c| c.paper))
    }
}

/// Those of `papers` that are not in `.fixtures/papers`.
pub fn missing(root: &Path, papers: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = papers
        .into_iter()
        .filter(|p| !root.join(".fixtures/papers").join(p).exists())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Said when golden papers are not there.
pub fn not_fetched(missing: &[String]) -> String {
    format!(
        "not fetched (cargo xtask fetch-fixtures): {}",
        missing.join(", ")
    )
}
