//! Where pages come from: the Wikipedia API (`api.rs`) or a folder of hand-written pages.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::Deserialize;

/// A page as the source gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPage {
    pub title: String,
    pub page_id: u64,
    pub revision: u64,
    pub wikitext: String,
    pub wikidata: Option<String>,
    pub redirects: Vec<String>,
}

/// What stage A knows of a page, without its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    pub title: String,
    pub page_id: u64,
    pub wikidata: Option<String>,
    /// The page's short description, such as "Numerical method for ...".
    pub description: Option<String>,
    pub redirects: Vec<String>,
}

/// What Wikidata says about an item: the English labels of its *instance of* classes, and its
/// English aliases.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// The pages and subcategories of a category.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Members {
    #[serde(default)]
    pub pages: Vec<String>,
    #[serde(default)]
    pub subcats: Vec<String>,
}

/// Most titles or items asked for at once (the API's limit for page texts and entities).
pub const BATCH: usize = 50;

pub trait Source {
    /// The members of `category` (its name without `Category:`).
    fn members(&mut self, category: &str) -> anyhow::Result<Members>;
    /// Ids, items and short descriptions of these titles (at most [`BATCH`]), no text; missing
    /// ones are left out, a redirect gives its target.
    fn heads(&mut self, titles: &[String]) -> anyhow::Result<Vec<Head>>;
    /// The pages with these titles (at most [`BATCH`]); missing ones are left out. A redirect
    /// title gives its target page.
    fn pages(&mut self, titles: &[String]) -> anyhow::Result<Vec<RawPage>>;
    /// The items with these ids (at most [`BATCH`]).
    fn items(&mut self, ids: &[String]) -> anyhow::Result<BTreeMap<String, Item>>;
    /// Requests sent over the network so far.
    fn requests(&self) -> u64 {
        0
    }
}

/// Hand-written pages in a folder (`fixtures/packs/sample/README.md`).
pub struct Folder {
    dir: PathBuf,
    categories: BTreeMap<String, Members>,
    pages: BTreeMap<String, PageEntry>,
    items: BTreeMap<String, Item>,
}

#[derive(Deserialize)]
struct PageEntry {
    file: String,
    page_id: u64,
    revision: u64,
    wikidata: Option<String>,
    #[serde(default)]
    redirects: Vec<String>,
    description: Option<String>,
}

fn table<T: serde::de::DeserializeOwned>(
    dir: &Path,
    file: &str,
    key: &str,
) -> anyhow::Result<BTreeMap<String, T>> {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    let mut doc: BTreeMap<String, BTreeMap<String, T>> =
        toml::from_str(&text).with_context(|| path.display().to_string())?;
    Ok(doc.remove(key).unwrap_or_default())
}

impl Folder {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            dir: dir.to_path_buf(),
            categories: table(dir, "categories.toml", "category")?,
            pages: table(dir, "pages.toml", "page")?,
            items: table(dir, "wikidata.toml", "item")?,
        })
    }
}

impl Source for Folder {
    fn heads(&mut self, titles: &[String]) -> anyhow::Result<Vec<Head>> {
        let mut out: Vec<Head> = Vec::new();
        for t in titles {
            let found = self
                .pages
                .iter()
                .find(|(title, e)| *title == t || e.redirects.contains(t));
            let Some((title, e)) = found else { continue };
            if out.iter().all(|h| &h.title != title) {
                out.push(Head {
                    title: title.clone(),
                    page_id: e.page_id,
                    wikidata: e.wikidata.clone(),
                    description: e.description.clone(),
                    redirects: e.redirects.clone(),
                });
            }
        }
        Ok(out)
    }

    fn members(&mut self, category: &str) -> anyhow::Result<Members> {
        Ok(self.categories.get(category).cloned().unwrap_or_default())
    }

    fn pages(&mut self, titles: &[String]) -> anyhow::Result<Vec<RawPage>> {
        let mut out: Vec<RawPage> = Vec::new();
        for t in titles {
            let found = self
                .pages
                .iter()
                .find(|(title, e)| *title == t || e.redirects.contains(t));
            let Some((title, e)) = found else { continue };
            if out.iter().any(|p| &p.title == title) {
                continue;
            }
            let path = self.dir.join("pages").join(&e.file);
            out.push(RawPage {
                title: title.clone(),
                page_id: e.page_id,
                revision: e.revision,
                wikitext: std::fs::read_to_string(&path)
                    .with_context(|| path.display().to_string())?,
                wikidata: e.wikidata.clone(),
                redirects: e.redirects.clone(),
            });
        }
        Ok(out)
    }

    fn items(&mut self, ids: &[String]) -> anyhow::Result<BTreeMap<String, Item>> {
        Ok(ids
            .iter()
            .filter_map(|id| self.items.get(id).map(|i| (id.clone(), i.clone())))
            .collect())
    }
}
