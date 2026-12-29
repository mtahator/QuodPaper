//! Passages, the hybrid index and locating quotes (contract: *Passages*, *Indexes*, *Locating*).
//!
//! The index is derived data under `index/` of the library folder: rebuilt from the papers when it
//! is missing or of an older chunker or embedding model.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{ObjectKind, PageObjects, PageText, Preparation, Stage, StageStatus};
use ep_knowledge_adapter_tantivy::Tantivy;
use ep_knowledge_contract::{
    CHUNKER, IndexInfo, IndexRequest, LocateRequest, Located, PaperId, Passage, PassageHit,
    PassageResults, PassageSearch, PassageVectors, Scope, TextVector, errors, events,
};
use ep_knowledge_core::blocks::{self, Area, AreaKind};
use ep_knowledge_core::fuse::{self, SHORT_LIST};
use ep_knowledge_core::hyphens::Words;
use ep_knowledge_core::index::{Embedder, ExactVectors, TextDoc, TextIndex, VectorIndex};
use ep_knowledge_core::locate::{self, PageChars};
use ep_knowledge_core::passage::{self, Section};
use ep_knowledge_core::{pages, split};
use ep_types::BlobRef;
use ep_workspace_contract::{Paper, ProjectInfo};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::Knowledge;
use super::meanings::{self, Group, KeptMeanings};

/// How many each list gives to the fusion.
const EACH: usize = 100;
/// Papers of an explicit scope indexed on the spot, at most.
const ON_THE_SPOT: usize = 20;

/// A paper's passages as kept on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    chunker: u32,
    /// Content hash of the file they were made from.
    file: String,
    info: IndexInfo,
    /// Made with what Document knows of the pages once the paper is prepared.
    #[serde(default)]
    prepared: bool,
    passages: Vec<Passage>,
}

/// The index of one library.
pub(crate) struct Store {
    pub(crate) dir: PathBuf,
    /// The embedding model whose vectors are loaded.
    model: Option<String>,
    text: Tantivy,
    vectors: RwLock<ExactVectors>,
    kept: RwLock<HashMap<String, Kept>>,
    /// What the abbreviations of each paper stand for, once found.
    meanings: RwLock<HashMap<String, Arc<KeptMeanings>>>,
    /// Which written-out forms stand in each paper, as far as it was asked: reading every paper
    /// again for each search takes a second in a large library.
    said: RwLock<HashMap<String, HashMap<String, bool>>>,
}

fn io(e: impl std::fmt::Display) -> CommandError {
    CommandError::failed("index", e.to_string())
}

/// A file name for a model id.
fn safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl Store {
    fn open(dir: &Path, model: Option<&str>) -> Result<Self, CommandError> {
        let text = Tantivy::open(&dir.join("text")).map_err(io)?;
        let mut kept = HashMap::new();
        if let Ok(rd) = std::fs::read_dir(dir.join("passages")) {
            for f in rd.flatten() {
                if let Ok(b) = std::fs::read(f.path())
                    && let Ok(k) = serde_json::from_slice::<Kept>(&b)
                {
                    kept.insert(k.info.paper.to_string(), k);
                }
            }
        }
        let mut vectors = ExactVectors::new();
        if let Some(m) = model {
            let vd = dir.join("vectors").join(safe(m));
            for p in kept.keys() {
                if let (Ok(ids), Ok(bytes)) = (
                    std::fs::read(vd.join(format!("{p}.ids.json"))),
                    std::fs::read(vd.join(format!("{p}.f16"))),
                ) && let Ok(ids) = serde_json::from_slice::<Vec<String>>(&ids)
                {
                    vectors.import(p, &ids, &bytes);
                }
            }
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            model: model.map(str::to_string),
            text,
            vectors: RwLock::new(vectors),
            kept: RwLock::new(kept),
            meanings: RwLock::default(),
            said: RwLock::default(),
        })
    }

    fn keep(&self, k: Kept, model: Option<&str>) -> Result<(), CommandError> {
        let p = k.info.paper.to_string();
        let pd = self.dir.join("passages");
        std::fs::create_dir_all(&pd).map_err(io)?;
        std::fs::write(
            pd.join(format!("{p}.json")),
            serde_json::to_vec(&k).map_err(io)?,
        )
        .map_err(io)?;
        if let Some(m) = model {
            let vd = self.dir.join("vectors").join(safe(m));
            std::fs::create_dir_all(&vd).map_err(io)?;
            let (ids, bytes) = self.vectors.read().export(&p);
            std::fs::write(
                vd.join(format!("{p}.ids.json")),
                serde_json::to_vec(&ids).map_err(io)?,
            )
            .map_err(io)?;
            std::fs::write(vd.join(format!("{p}.f16")), bytes).map_err(io)?;
        }
        // Both at once: what is read of the old text is never kept for the new one.
        let mut kept = self.kept.write();
        self.said.write().remove(&p);
        kept.insert(p, k);
        Ok(())
    }

    /// The papers indexed.
    pub(crate) fn papers(&self) -> Vec<String> {
        let mut all: Vec<String> = self.kept.read().keys().cloned().collect();
        all.sort_unstable();
        all
    }

    /// The passages of a paper that are there.
    pub(crate) fn passages(&self, paper: &str) -> Vec<Passage> {
        let kept = self.kept.read();
        kept.get(paper)
            .map(|k| k.passages.clone())
            .unwrap_or_default()
    }

    /// What the abbreviations of an indexed paper stand for: found once per file, then kept.
    pub(crate) fn meanings(&self, paper: &str) -> Option<Arc<KeptMeanings>> {
        let file = self.kept.read().get(paper)?.file.clone();
        if let Some(m) = self.meanings.read().get(paper)
            && m.file == file
        {
            return Some(m.clone());
        }
        let dir = self.dir.join("meanings");
        let at = dir.join(format!("{paper}.json"));
        let kept = std::fs::read(&at)
            .ok()
            .and_then(|b| serde_json::from_slice::<KeptMeanings>(&b).ok())
            .filter(|m| m.version == meanings::VERSION && m.file == file);
        let of = kept.unwrap_or_else(|| {
            let of = meanings::found_in(&file, &self.passages(paper));
            // Kept to be there at once next time; without it they are found again.
            let written = std::fs::create_dir_all(&dir)
                .map_err(io)
                .and_then(|()| serde_json::to_vec(&of).map_err(io))
                .and_then(|b| std::fs::write(&at, b).map_err(io));
            if let Err(e) = written {
                tracing::info!(%e, "meanings not kept");
            }
            of
        });
        let of = Arc::new(of);
        self.meanings.write().insert(paper.to_string(), of.clone());
        Some(of)
    }

    /// Which of the written-out forms stand in an indexed paper: looked for once, then known.
    pub(crate) fn says(&self, paper: &str, longs: &[String]) -> Vec<bool> {
        let known = |said: &HashMap<String, HashMap<String, bool>>| -> Option<Vec<bool>> {
            let of = said.get(paper)?;
            longs.iter().map(|l| of.get(l).copied()).collect()
        };
        if let Some(all) = known(&self.said.read()) {
            return all;
        }
        let kept = self.kept.read();
        let Some(k) = kept.get(paper) else {
            return vec![false; longs.len()];
        };
        let all = meanings::said_in(&k.passages, longs);
        let mut said = self.said.write();
        let of = said.entry(paper.to_string()).or_default();
        of.extend(longs.iter().cloned().zip(all.iter().copied()));
        all
    }

    /// Those of every paper of the index.
    pub(crate) fn all_meanings(&self) -> Vec<Arc<KeptMeanings>> {
        self.papers()
            .iter()
            .filter_map(|p| self.meanings(p))
            .collect()
    }

    /// The vectors a paper has of this model, by the text they were made of.
    fn vectors_by_text(&self, paper: &str, model: &str) -> HashMap<String, Vec<f32>> {
        let kept = self.kept.read();
        let Some(k) = kept
            .get(paper)
            .filter(|k| k.info.embedder.as_deref() == Some(model))
        else {
            return HashMap::new();
        };
        let mut by_id = self.vectors.read().of(paper);
        // Not of one making: which text a vector belongs to is not sure.
        if by_id.len() != k.passages.len() {
            return HashMap::new();
        }
        k.passages
            .iter()
            .filter_map(|p| Some((p.read(), by_id.remove(&p.id)?)))
            .collect()
    }

    fn passage(&self, id: &str) -> Option<Passage> {
        let (paper, n) = id.rsplit_once('/')?;
        let n: usize = n.parse().ok()?;
        self.kept.read().get(paper)?.passages.get(n).cloned()
    }
}

/// The pages as the locating core reads them.
pub(crate) fn chars(texts: &[PageText]) -> Vec<PageChars<'_>> {
    texts
        .iter()
        .map(|t| PageChars {
            page: t.page,
            text: &t.text,
            boxes: &t.boxes,
        })
        .collect()
}

/// Where vectors come from: an embedder given to the engine (tests), or the embedding model of
/// Inference (`inference.embed`, plan 2026-12-12 B1).
#[derive(Clone)]
enum Vectors {
    Given(Arc<dyn Embedder>),
    Inference(String),
}

impl Vectors {
    fn model(&self) -> String {
        match self {
            Self::Given(e) => e.model(),
            Self::Inference(m) => m.clone(),
        }
    }
}

/// How long the answer "which embedding model" (or a failure) is kept before asking again.
const ASK_AGAIN_MS: i64 = 60_000;
/// Texts in one `inference.embed` call.
const EMBED_BATCH: usize = 32;

impl Knowledge {
    /// Use `e` for vectors (tests; otherwise the embedding model of Inference, when one is found).
    pub fn use_embedder(&self, e: Arc<dyn Embedder>) {
        *self.embedder.write() = Some(e);
        *self.store.lock() = None;
    }

    /// Where vectors come from now, if anywhere.
    async fn vectors_from(&self, cx: &Cx) -> Option<Vectors> {
        if let Some(e) = self.embedder.read().clone() {
            return Some(Vectors::Given(e));
        }
        let now = cx.clock.now_ms();
        if let Some((at, m)) = self.embed_seen.lock().clone()
            && now - at < ASK_AGAIN_MS
        {
            return m.map(Vectors::Inference);
        }
        let m: Option<String> = self
            .call::<Option<ep_inference_contract::Embedder>>(cx, "inference.embedder", json!(null))
            .await
            .ok()
            .flatten()
            .map(|e| e.model);
        *self.embed_seen.lock() = Some((now, m.clone()));
        m.map(Vectors::Inference)
    }

    /// Vectors of `texts` (`query`: a search, else passages). A failure of Inference is kept for a
    /// minute, so that search goes on by words alone and papers are not indexed again and again.
    async fn embed(
        &self,
        cx: &Cx,
        from: &Vectors,
        texts: &[String],
        query: bool,
    ) -> Result<Vec<Vec<f32>>, CommandError> {
        match from {
            Vectors::Given(e) => {
                let mut all = vec![];
                for chunk in texts.chunks(EMBED_BATCH) {
                    if cx.is_cancelled() {
                        return Err(CommandError::Cancelled);
                    }
                    all.extend(
                        e.embed(chunk)
                            .map_err(|m| CommandError::failed("embedding", m))?,
                    );
                }
                Ok(all)
            }
            Vectors::Inference(_) => {
                let mut all = vec![];
                for chunk in texts.chunks(EMBED_BATCH) {
                    let out: Result<ep_inference_contract::Embedded, _> = self
                        .call(
                            cx,
                            "inference.embed",
                            json!({ "texts": chunk, "kind": if query { "query" } else { "passage" } }),
                        )
                        .await;
                    match out {
                        Ok(o) if o.vectors.len() == chunk.len() => all.extend(o.vectors),
                        Ok(_) => {
                            return Err(CommandError::failed(
                                "embedding",
                                "wrong number of vectors",
                            ));
                        }
                        Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                        Err(e) => {
                            tracing::warn!(%e, "no vectors; search by words alone for a minute");
                            *self.embed_seen.lock() = Some((cx.clock.now_ms(), None));
                            return Err(e);
                        }
                    }
                }
                Ok(all)
            }
        }
    }

    /// Vectors of the passages of a paper. Cut again, most of them stay as they are: the vectors of
    /// those are taken over.
    async fn vectors_of(
        &self,
        cx: &Cx,
        st: &Store,
        from: &Vectors,
        paper: &str,
        texts: &[String],
    ) -> Result<Vec<Vec<f32>>, CommandError> {
        let before = st.vectors_by_text(paper, &from.model());
        let new: Vec<String> = texts
            .iter()
            .filter(|t| !before.contains_key(*t))
            .cloned()
            .collect();
        let mut made = self.embed(cx, from, &new, false).await?.into_iter();
        Ok(texts
            .iter()
            .filter_map(|t| before.get(t).cloned().or_else(|| made.next()))
            .collect())
    }

    /// The index of the library that is open.
    pub(crate) async fn store(&self, cx: &Cx) -> Result<Arc<Store>, CommandError> {
        let p: Option<ProjectInfo> = self.call(cx, "workspace.current", json!(null)).await?;
        let p = p.ok_or_else(|| CommandError::failed("no_project", "open a library first"))?;
        let dir = PathBuf::from(&p.folder).join("index");
        let model = self.vectors_from(cx).await.map(|v| v.model());
        let mut s = self.store.lock();
        if let Some(st) = s.as_ref()
            && st.dir == dir
            && st.model == model
        {
            return Ok(st.clone());
        }
        let st = Arc::new(Store::open(&dir, model.as_deref())?);
        *s = Some(st.clone());
        Ok(st)
    }

    /// Make a paper's passages and index them (when missing or old).
    ///
    /// # Errors
    /// The paper has no text, or an engine failed.
    pub async fn index_paper(&self, cx: &Cx, i: IndexRequest) -> Result<IndexInfo, CommandError> {
        let st = self.store(cx).await?;
        let item = self.item(cx, i.paper).await?;
        let from = self.vectors_from(cx).await;
        let mut model = from.as_ref().map(Vectors::model);
        if !i.force
            && let Some(k) = st.kept.read().get(&item.id)
            && k.chunker == CHUNKER
            && k.file == item.file.hash.to_string()
            && k.info.embedder == model
            && st.text.count(&item.id) == k.passages.len()
        {
            return Ok(k.info.clone());
        }
        let mut texts = self.page_texts(cx, &item.file).await?;
        let heads = self.headings(cx, &item.file).await;
        let plain: Vec<String> = texts.iter().map(|t| t.text.clone()).collect();
        let plain = split::without_running(&plain);
        let pieces = split::split(&pages::joined(&plain, &heads), &heads);
        // Placed on the pages without what runs along them.
        for (t, p) in texts.iter_mut().zip(plain) {
            t.text = p;
        }
        let (areas, prepared) = self.areas(cx, &item.file).await;
        let lines: Vec<_> = chars(&texts)
            .iter()
            .map(|p| blocks::lines(p, &areas))
            .collect();
        let mut read = vec![0; lines.len()];
        let roles = split::roles(&pieces);
        let sections: Vec<Section> = pieces
            .iter()
            .zip(roles)
            .enumerate()
            .map(|(n, (p, r))| Section {
                id: format!("s{}", n + 1),
                title: ep_knowledge_core::head(&p.title, 160).to_string(),
                role: r.unwrap_or_default(),
                units: blocks::units(&p.parts, &lines, &mut read),
            })
            .collect();
        let paper = i.paper;
        let passages = passage::passages(&paper, &sections, &chars(&texts));
        if passages.is_empty() {
            return Err(CommandError::failed(
                errors::NOT_INDEXED,
                "no passage of this paper could be placed",
            ));
        }
        let docs: Vec<TextDoc> = passages
            .iter()
            .map(|p| TextDoc {
                id: p.id.clone(),
                paper: item.id.clone(),
                text: p.read(),
                section: p.section_title.clone(),
            })
            .collect();
        st.text.put(&item.id, &docs).map_err(io)?;
        let mut vectors = 0;
        if let Some(from) = &from {
            let texts: Vec<String> = passages.iter().map(Passage::read).collect();
            match self.vectors_of(cx, &st, from, &item.id, &texts).await {
                Ok(all) => {
                    let ids: Vec<String> = passages.iter().map(|p| p.id.clone()).collect();
                    let mut v = st.vectors.write();
                    v.put(&item.id, &ids, &all);
                    vectors = v.count(&item.id);
                }
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                // Given vectors failing is a fault; Inference failing leaves words alone.
                Err(e) if matches!(from, Vectors::Given(_)) => return Err(e),
                Err(_) => model = None,
            }
        }
        let info = IndexInfo {
            paper,
            passages: u32::try_from(passages.len()).unwrap_or(u32::MAX),
            vectors: u32::try_from(vectors).unwrap_or(u32::MAX),
            chunker: CHUNKER,
            embedder: model.clone(),
            made_ms: cx.clock.now_ms(),
        };
        st.keep(
            Kept {
                chunker: CHUNKER,
                file: item.file.hash.to_string(),
                info: info.clone(),
                prepared,
                passages,
            },
            model.as_deref(),
        )?;
        // What its abbreviations stand for is ready when it is asked for.
        st.meanings(&item.id);
        if let Ok(bus) = self.bus() {
            bus.events()
                .publish(events::INDEXED, json!(info), cx.clock.now_ms());
        }
        Ok(info)
    }

    /// What Document knows of the pages, and whether it has looked at them: nothing is waited
    /// for, a paper not prepared yet is cut by its text and where its lines stand.
    async fn areas(&self, cx: &Cx, file: &BlobRef) -> (Vec<Area>, bool) {
        let state: Result<Preparation, _> = self
            .call(cx, "document.preparation", json!({ "file": file }))
            .await;
        let pages = state.ok().and_then(|p| {
            p.stages
                .into_iter()
                .find(|s| s.stage == Stage::Objects && s.status == StageStatus::Done)
                .map(|s| s.total)
        });
        let Some(pages) = pages else {
            return (vec![], false);
        };
        let mut out = vec![];
        for page in 1..=pages {
            let on: Result<PageObjects, _> = self
                .call(
                    cx,
                    "document.objects",
                    json!({ "file": file, "page": page }),
                )
                .await;
            let Ok(on) = on else { return (vec![], false) };
            // From the text alone it knows no more than is found here.
            if !on.detected {
                continue;
            }
            out.extend(on.objects.iter().filter_map(|o| {
                let kind = match o.kind {
                    // Printed code stays in the text that explains it.
                    ObjectKind::Table => AreaKind::Rows,
                    ObjectKind::Equation => AreaKind::Equation,
                    ObjectKind::Text | ObjectKind::ListItem | ObjectKind::Statement => {
                        AreaKind::Paragraph
                    }
                    _ => return None,
                };
                let r = &o.rect;
                Some(Area {
                    page,
                    kind,
                    rect: [r.x0, r.y0, r.x1, r.y1],
                })
            }));
        }
        (out, true)
    }

    /// A file was prepared: its paper, when it is indexed without what is known now, is cut and
    /// indexed again.
    pub(crate) async fn prepared(&self, cx: &Cx, file: &str) {
        let Ok(st) = self.store(cx).await else { return };
        let papers: Vec<PaperId> = {
            let kept = st.kept.read();
            kept.values()
                .filter(|k| k.file == file && k.chunker == CHUNKER && !k.prepared)
                .map(|k| k.info.paper)
                .collect()
        };
        for paper in papers {
            let again = IndexRequest { paper, force: true };
            if let Err(e) = self.index_paper(cx, again).await {
                tracing::info!(%e, "a prepared paper was not indexed again");
            }
        }
    }

    /// What is indexed.
    pub(crate) async fn index_infos(
        &self,
        cx: &Cx,
        papers: Option<Vec<PaperId>>,
    ) -> Result<Vec<IndexInfo>, CommandError> {
        let st = self.store(cx).await?;
        let k = st.kept.read();
        let only: Option<HashSet<String>> =
            papers.map(|p| p.iter().map(ToString::to_string).collect());
        let mut out: Vec<IndexInfo> = k
            .values()
            .filter(|k| {
                only.as_ref()
                    .is_none_or(|o| o.contains(&k.info.paper.to_string()))
            })
            .map(|k| k.info.clone())
            .collect();
        out.sort_by_key(|i| i.paper.to_string());
        Ok(out)
    }

    /// The passages of a paper (made when missing).
    pub(crate) async fn passages_of(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<Vec<Passage>, CommandError> {
        self.index_paper(
            cx,
            IndexRequest {
                paper,
                force: false,
            },
        )
        .await?;
        let st = self.store(cx).await?;
        let k = st.kept.read();
        Ok(k.get(&paper.to_string())
            .map(|k| k.passages.clone())
            .unwrap_or_default())
    }

    /// The vectors a paper has, with the model that made them. Nothing is indexed or embedded.
    pub(crate) async fn passage_vectors(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<PassageVectors, CommandError> {
        let st = self.store(cx).await?;
        let paper = paper.to_string();
        let model = st
            .kept
            .read()
            .get(&paper)
            .and_then(|k| k.info.embedder.clone());
        let Some(model) = model else {
            return Ok(PassageVectors::default());
        };
        let vectors: Vec<TextVector> = st
            .vectors_by_text(&paper, &model)
            .into_iter()
            .map(|(text, vector)| TextVector { text, vector })
            .collect();
        Ok(PassageVectors {
            model: (!vectors.is_empty()).then_some(model),
            vectors,
        })
    }

    /// The papers of a scope; `None` is the whole library. Of several papers named, those no longer
    /// in the library are left out: the index and the workspace still know a removed one.
    pub(crate) async fn scope_papers(
        &self,
        cx: &Cx,
        scope: &Scope,
    ) -> Result<Option<Vec<PaperId>>, CommandError> {
        if let Some(p) = &scope.papers {
            if p.len() < 2 {
                return Ok(Some(p.clone()));
            }
            let there = self.papers_there(cx).await?;
            let left: Vec<PaperId> = p
                .iter()
                .filter(|p| there.contains(&p.to_string()))
                .copied()
                .collect();
            if left.is_empty() {
                return Err(CommandError::failed(
                    "not_found",
                    "these papers are no longer in the library",
                ));
            }
            return Ok(Some(left));
        }
        if let Some(c) = &scope.collection {
            let papers: Vec<Paper> = self
                .call(
                    cx,
                    "workspace.list_papers",
                    json!({ "collection": c, "limit": 100_000, "offset": 0, "sort": "added" }),
                )
                .await?;
            return Ok(Some(papers.into_iter().map(|p| p.id).collect()));
        }
        Ok(None)
    }

    /// The ids of every paper in the library.
    async fn papers_there(&self, cx: &Cx) -> Result<HashSet<String>, CommandError> {
        const PAGE: usize = 10_000;
        let mut there: HashSet<String> = HashSet::new();
        let mut offset = 0;
        loop {
            let page: Vec<Paper> = self
                .call(
                    cx,
                    "workspace.list_papers",
                    json!({ "limit": PAGE, "offset": offset, "sort": "added" }),
                )
                .await?;
            offset += page.len();
            let full = page.len() == PAGE;
            there.extend(page.into_iter().map(|p| p.id.to_string()));
            if !full {
                return Ok(there);
            }
        }
    }

    /// The papers a search of the whole library may show: `None` when every paper of the index is
    /// in the library. The index keeps removed papers, which can be restored.
    async fn not_removed(
        &self,
        cx: &Cx,
        st: &Store,
    ) -> Result<Option<HashSet<String>>, CommandError> {
        let there = self.papers_there(cx).await?;
        let gone = st.papers().iter().any(|p| !there.contains(p));
        Ok(gone.then_some(there))
    }

    /// Index the papers that are not; one without text is simply not found.
    async fn index_these(&self, cx: &Cx, papers: &[PaperId]) -> Result<(), CommandError> {
        for paper in papers {
            let ask = IndexRequest {
                paper: *paper,
                force: false,
            };
            if let Err(CommandError::Cancelled) = self.index_paper(cx, ask).await {
                return Err(CommandError::Cancelled);
            }
        }
        Ok(())
    }

    /// Hybrid search over passages.
    ///
    /// # Errors
    /// An engine failed.
    pub async fn search(&self, cx: &Cx, i: PassageSearch) -> Result<PassageResults, CommandError> {
        let papers = self.scope_papers(cx, &i.scope).await?;
        if let Some(ps) = &papers
            && ps.len() <= ON_THE_SPOT
        {
            self.index_these(cx, ps).await?;
        }
        let st = self.store(cx).await?;
        let allow: Option<HashSet<String>> = match papers {
            Some(p) => Some(p.iter().map(ToString::to_string).collect()),
            None => self.not_removed(cx, &st).await?,
        };
        // An abbreviation is searched with the words it stands for, in the papers where it does.
        let groups = self.groups(cx, &st, &i.query, allow.as_ref()).await?;
        let t0 = std::time::Instant::now();
        let mut searches = by_meaning(&i.query, &groups, allow.as_ref(), || st.papers());
        let mut texts = vec![];
        for s in &searches {
            texts.push(
                st.text
                    .search(&s.query, s.papers.as_ref(), EACH)
                    .map_err(io)?,
            );
        }
        let text = in_turn(texts);
        let text_us = elapsed(t0);
        let t1 = std::time::Instant::now();
        let from = self.vectors_from(cx).await;
        let mut used_vectors = false;
        let vectors = match from {
            Some(from)
                if !st.vectors.read().is_empty() && st.model.as_deref() == Some(&from.model()) =>
            {
                let queries: Vec<String> = searches.iter().map(|s| s.query.clone()).collect();
                match self.embed(cx, &from, &queries, true).await {
                    Ok(q) => {
                        used_vectors = true;
                        let of = st.vectors.read();
                        in_turn(
                            q.iter()
                                .zip(&searches)
                                .map(|(q, s)| of.search(q, s.papers.as_ref(), EACH))
                                .collect(),
                        )
                    }
                    Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                    Err(e) if matches!(from, Vectors::Given(_)) => return Err(e),
                    Err(_) => vec![],
                }
            }
            _ => vec![],
        };
        let vector_us = elapsed(t1);
        let fused = fuse::rrf(&text, &vectors);
        let top = fused.first().map_or(1.0, |f| f.rrf).max(f32::EPSILON);
        for s in &mut searches {
            s.words = fuse::query_words(&s.query);
        }
        let words = fuse::query_words(&i.query);
        let differ = meanings::differ(&groups);
        let mut hits: Vec<PassageHit> = fused
            .iter()
            .take(SHORT_LIST)
            .filter_map(|f| {
                let p = st.passage(&f.id)?;
                let paper = p.paper.to_string();
                let (mut score, mut terms) = fuse::rerank_score(f.rrf / top, &words, &p, &i.kinds);
                // Said with the written-out words it is found just as well.
                for s in searches.iter().filter(|s| s.holds(&paper)) {
                    let (long, met) = fuse::rerank_score(f.rrf / top, &s.words, &p, &i.kinds);
                    if long > score {
                        (score, terms) = (long, met);
                    }
                }
                let of = groups.iter().find(|g| differ && g.papers.contains(&paper));
                Some(PassageHit {
                    passage: p,
                    score,
                    text_rank: f.text_rank,
                    vector_rank: f.vector_rank,
                    terms,
                    meaning: of.map(|g| g.said.clone()),
                })
            })
            .filter(|h| i.kinds.is_empty() || i.kinds.contains(&h.passage.kind))
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        hits.truncate(i.limit.unwrap_or(10).clamp(1, 50) as usize);
        Ok(PassageResults {
            hits,
            text_us,
            vector_us,
            used_vectors,
        })
    }

    /// A quote's exact place.
    ///
    /// # Errors
    /// The paper has no text, or an engine failed.
    pub async fn locate(&self, cx: &Cx, i: LocateRequest) -> Result<Option<Located>, CommandError> {
        let item = self.item(cx, i.paper).await?;
        let texts = self.page_texts(cx, &item.file).await?;
        Ok(located(&texts, &i.quote, i.page))
    }
}

/// One search of several: its words, and the papers it is for.
struct ByMeaning {
    query: String,
    words: Vec<String>,
    /// All papers of the search when none are named.
    papers: Option<HashSet<String>>,
}

impl ByMeaning {
    fn holds(&self, paper: &str) -> bool {
        self.papers.as_ref().is_none_or(|p| p.contains(paper))
    }
}

/// The searches a question is: one for each meaning, in the papers with that meaning, and one with
/// its own words in the rest. With one meaning in all it is one search with the words of it.
fn by_meaning(
    query: &str,
    groups: &[Group],
    allow: Option<&HashSet<String>>,
    all: impl FnOnce() -> Vec<String>,
) -> Vec<ByMeaning> {
    let one = |query: &str, papers| ByMeaning {
        query: query.to_string(),
        words: vec![],
        papers,
    };
    match groups {
        [] => vec![one(query, allow.cloned())],
        [g] => vec![one(&g.query, allow.cloned())],
        _ => {
            let mut out: Vec<ByMeaning> = groups
                .iter()
                .map(|g| one(&g.query, Some(g.papers.clone())))
                .collect();
            let rest: HashSet<String> = allow
                .map_or_else(all, |a| a.iter().cloned().collect())
                .into_iter()
                .filter(|p| !groups.iter().any(|g| g.papers.contains(p)))
                .collect();
            if !rest.is_empty() {
                out.push(one(query, Some(rest)));
            }
            out
        }
    }
}

/// The lists as one: the first of each, then the second of each; what stands in two counts once.
fn in_turn(mut lists: Vec<Vec<(String, f32)>>) -> Vec<(String, f32)> {
    if lists.len() == 1 {
        return lists.pop().unwrap_or_default();
    }
    let mut seen = HashSet::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    (0..longest)
        .flat_map(|n| lists.iter().filter_map(move |l| l.get(n)))
        .filter(|(id, _)| seen.insert(id.clone()))
        .cloned()
        .collect()
}

/// Where `quote` stands in `texts`.
pub(crate) fn located(texts: &[PageText], quote: &str, near: Option<u32>) -> Option<Located> {
    let pages = chars(texts);
    let f = locate::locate(&pages, quote, near)?;
    let quads: Vec<_> = f
        .spans
        .iter()
        .flat_map(|&(pi, a, e)| locate::quads(&pages[pi], a, e))
        .collect();
    let matched = f
        .spans
        .iter()
        .map(|&(pi, a, e)| locate::printed(&pages[pi], a, e))
        .collect::<Vec<_>>()
        .join(" ");
    let matched = if Words::broken(&matched) {
        Words::of(texts.iter().map(|t| t.text.as_str())).mend(&matched)
    } else {
        matched
    };
    Some(Located {
        page: quads.first().map_or(pages[f.spans[0].0].page, |q| q.page),
        quads,
        exact: f.exact,
        score: f.score,
        matched,
    })
}

fn elapsed(t: std::time::Instant) -> u64 {
    u64::try_from(t.elapsed().as_micros()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looking for every abbreviation of every paper made a search in 200 papers take seconds.
    #[test]
    fn a_question_looks_only_for_its_own_abbreviations() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(dir.path(), None).unwrap();
        let ids = [1, 2].map(|n| PaperId::from_uuid(uuid::Uuid::from_u128(n)));
        let texts = [
            "We use a rotating shear apparatus (RSA) and a folded tube heater (FTH).",
            "The RSA and the FTH are old. A rotating shear apparatus is large, a folded tube heater is not.",
        ];
        let keep = |paper: PaperId, text: &str| {
            let passage = Passage {
                id: format!("{paper}/0"),
                paper,
                n: 0,
                section: "s1".into(),
                section_title: String::new(),
                role: ep_knowledge_contract::Role::default(),
                kind: ep_knowledge_contract::PassageKind::Text,
                pages: [1, 1],
                text: text.into(),
                quads: vec![],
                lead: None,
                table: false,
            };
            let info = IndexInfo {
                paper,
                passages: 1,
                vectors: 0,
                chunker: CHUNKER,
                embedder: None,
                made_ms: 0,
            };
            let kept = Kept {
                chunker: CHUNKER,
                file: text.into(),
                info,
                prepared: false,
                passages: vec![passage],
            };
            st.keep(kept, None).unwrap();
        };
        for (paper, text) in ids.iter().zip(texts) {
            keep(*paper, text);
        }
        let of = |asked: &[&str]| -> Vec<String> {
            let asked: Vec<String> = asked.iter().map(ToString::to_string).collect();
            let elsewhere = meanings::defined(&st, &asked);
            let all = Knowledge::meanings_in(&st, &ids[1].to_string(), &elsewhere);
            all.into_iter().map(|m| m.short).collect()
        };
        assert_eq!(of(&["FTH", "RSA"]), ["FTH", "RSA"]);
        assert_eq!(of(&["RSA"]), ["RSA"]);
        assert_eq!(of(&["XYZ"]), [""; 0]);
        // Asked again it is known, until the paper has another text.
        assert_eq!(of(&["RSA"]), ["RSA"]);
        keep(ids[1], "The RSA is old, and nothing tells what it is.");
        assert_eq!(of(&["RSA"]), [""; 0]);
    }
}
