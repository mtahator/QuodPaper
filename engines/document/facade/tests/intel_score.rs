//! Document intelligence measured against hand-checked labels (plan-2026-12-12-m6-m8.md, A0).
//!
//! `fixtures/golden/intel/<paper>.toml` holds, for each golden paper, every reference entry,
//! every citation marker with its entries, every figure/table mention with its targets and every
//! figure/table box. `intel_score` (ignored; run through `cargo xtask intel-score`) runs the
//! engine on each paper and writes precision, recall and F1 to `target/intel-score.json`.
//! The scoring itself is tested on small made-up cases, so it runs in every test pass.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::cast_precision_loss
)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{Bus, Envelope};
use ep_document::{BlobAccess, Document};
use ep_document_contract::{CitationMarker, Mention, ObjectKind, PageObjects, Reference};
use ep_types::{BlobRef, Hash, MediaType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// ---------------------------------------------------------------- labels

#[derive(Deserialize)]
struct Golden {
    paper: String,
    pages: u32,
    #[serde(default)]
    reference: Vec<GoldRef>,
    #[serde(default)]
    marker: Vec<GoldMarker>,
    #[serde(default)]
    mention: Vec<GoldMention>,
    #[serde(default)]
    object: Vec<GoldObject>,
}

#[derive(Deserialize)]
struct GoldRef {
    n: u32,
    start: String,
}

#[derive(Deserialize)]
struct GoldMarker {
    page: u32,
    entries: Vec<u32>,
}

#[derive(Deserialize)]
struct GoldMention {
    page: u32,
    targets: Vec<GoldTarget>,
}

#[derive(Deserialize)]
struct GoldTarget {
    label: String,
    state: String,
}

#[derive(Deserialize)]
struct GoldObject {
    label: String,
    page: u32,
    rect: [f32; 4],
}

// ---------------------------------------------------------------- scoring

/// Precision, recall and F1 of one measure.
#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq)]
struct Score {
    /// What the engine found that the labels confirm.
    hits: usize,
    /// What the engine found.
    found: usize,
    /// What the labels hold.
    labelled: usize,
}

impl Score {
    fn precision(self) -> f32 {
        if self.found == 0 {
            1.0
        } else {
            self.hits as f32 / self.found as f32
        }
    }
    fn recall(self) -> f32 {
        if self.labelled == 0 {
            1.0
        } else {
            self.hits as f32 / self.labelled as f32
        }
    }
    fn f1(self) -> f32 {
        let (p, r) = (self.precision(), self.recall());
        if p + r == 0.0 {
            0.0
        } else {
            2.0 * p * r / (p + r)
        }
    }
    fn add(self, o: Self) -> Self {
        Self {
            hits: self.hits + o.hits,
            found: self.found + o.found,
            labelled: self.labelled + o.labelled,
        }
    }
}

/// Lower case letters and digits only, accents and marks dropped: "Ågren, G.I., Hyv¨onen" → "agrengihyvonen".
fn fold(s: &str) -> String {
    s.chars()
        .filter_map(|c| {
            let c = match c {
                'à'..='å' | 'À'..='Å' => 'a',
                'è'..='ë' | 'È'..='Ë' => 'e',
                'ì'..='ï' | 'Ì'..='Ï' => 'i',
                'ò'..='ö' | 'ø' | 'Ò'..='Ö' | 'Ø' => 'o',
                'ù'..='ü' | 'Ù'..='Ü' => 'u',
                'ñ' | 'Ñ' => 'n',
                'ç' | 'Ç' => 'c',
                'ﬁ' => return Some("fi".to_string()),
                'ﬂ' => return Some("fl".to_string()),
                c => c,
            };
            c.is_alphanumeric().then(|| c.to_lowercase().to_string())
        })
        .collect()
}

/// The entry's text without a leading printed label ("12.", "[12]").
fn entry_start(text: &str) -> String {
    let t = text.trim_start();
    let t = t.trim_start_matches(['[', '(']);
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let t = if digits > 0 && digits <= 3 {
        t[digits..].trim_start_matches([']', ')', '.', ' '])
    } else {
        t
    };
    fold(t).chars().take(24).collect()
}

/// Pairs engine entries with labelled ones by how they start; returns engine index → label n.
fn match_references(found: &[String], gold: &[GoldRef]) -> (Score, HashMap<u32, u32>) {
    let keys: Vec<String> = gold.iter().map(|g| entry_start(&g.start)).collect();
    let mut taken = vec![false; gold.len()];
    let mut map = HashMap::new();
    for (i, text) in found.iter().enumerate() {
        let k = entry_start(text);
        if k.len() < 6 {
            continue;
        }
        let near = keys
            .iter()
            .enumerate()
            .find(|(j, g)| !taken[*j] && (g.starts_with(&k) || k.starts_with(g.as_str())));
        if let Some((j, _)) = near {
            taken[j] = true;
            map.insert(u32::try_from(i).unwrap(), gold[j].n);
        }
    }
    (
        Score {
            hits: map.len(),
            found: found.len(),
            labelled: gold.len(),
        },
        map,
    )
}

/// Items of `a` not matched in `b` (as multisets).
fn minus<T: std::hash::Hash + Eq + Clone>(a: &[T], b: &[T]) -> Vec<T> {
    let mut left: HashMap<&T, usize> = HashMap::new();
    for x in b {
        *left.entry(x).or_default() += 1;
    }
    let mut out = Vec::new();
    for x in a {
        match left.get_mut(x) {
            Some(n) if *n > 0 => *n -= 1,
            _ => out.push(x.clone()),
        }
    }
    out
}

/// Multiset overlap of `(page, item)` pairs.
fn overlap<T: std::hash::Hash + Eq + Clone>(found: &[T], labelled: &[T]) -> Score {
    let mut left: HashMap<&T, usize> = HashMap::new();
    for x in labelled {
        *left.entry(x).or_default() += 1;
    }
    let mut hits = 0;
    for x in found {
        if let Some(n) = left.get_mut(x)
            && *n > 0
        {
            *n -= 1;
            hits += 1;
        }
    }
    Score {
        hits,
        found: found.len(),
        labelled: labelled.len(),
    }
}

fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = w * h;
    let area = |r: [f32; 4]| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let union = area(a) + area(b) - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// "Fig. 3", "FIGURE 3", "Table 2" → "Figure 3" / "Table 2".
fn norm_label(label: &str) -> String {
    let l = label.trim();
    let (word, rest) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
    let w = word.to_lowercase();
    let word = if w.starts_with("fig") {
        "Figure"
    } else if w.starts_with("tab") {
        "Table"
    } else if w.starts_with("eq") {
        "Equation"
    } else {
        word
    };
    format!("{word} {}", rest.trim().trim_end_matches(['.', ':', '|']))
}

/// One engine box: page, kind, label, rect.
struct Found {
    page: u32,
    label: Option<String>,
    rect: [f32; 4],
}

/// Figure and table boxes: a labelled box is found when one engine box of that page has
/// `IoU` ≥ 0.85; the label must agree too for `labelled_right`.
fn score_objects(found: &[Found], gold: &[GoldObject]) -> (Score, usize) {
    let mut used = vec![false; found.len()];
    let (mut hits, mut labelled_right) = (0, 0);
    for g in gold {
        let best = found
            .iter()
            .enumerate()
            .filter(|(i, f)| !used[*i] && f.page == g.page)
            .map(|(i, f)| (i, iou(f.rect, g.rect)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, v)) = best
            && v >= 0.85
        {
            used[i] = true;
            hits += 1;
            if found[i].label.as_deref().map(norm_label).as_deref() == Some(g.label.as_str()) {
                labelled_right += 1;
            }
        }
    }
    (
        Score {
            hits,
            found: found.len(),
            labelled: gold.len(),
        },
        labelled_right,
    )
}

// ---------------------------------------------------------------- the scorer's own test

#[test]
fn the_scorer_counts_hits_misses_and_extras() {
    let gold = vec![
        GoldRef {
            n: 1,
            start: "Dale, V. H., Parish, E., Kline, K. L., &".into(),
        },
        GoldRef {
            n: 2,
            start: "Ågren, G.I., Hyv¨onen, R., 2003. Changes".into(),
        },
    ];
    let found = vec![
        "[1] Dale, V. H., Parish, E., Kline, K. L., & Tobin, E. (2017).".to_string(),
        "Ågren, G.I., Hyvönen, R., 2003. Changes in carbon stores".to_string(),
        "17571707, 2023, 2, Downloaded from https://onlinelibrary".to_string(),
    ];
    let (s, map) = match_references(&found, &gold);
    assert_eq!((s.hits, s.found, s.labelled), (2, 3, 2));
    assert_eq!(map.get(&1), Some(&2));
    assert!((s.precision() - 2.0 / 3.0).abs() < 1e-6 && (s.recall() - 1.0).abs() < 1e-6);

    let links = overlap(&[(3, 1), (3, 1), (4, 2)], &[(3, 1), (4, 2), (4, 3)]);
    assert_eq!((links.hits, links.found, links.labelled), (2, 3, 3));

    let boxes = [
        Found {
            page: 2,
            label: Some("Fig. 1".into()),
            rect: [10.0, 10.0, 110.0, 110.0],
        },
        Found {
            page: 2,
            label: None,
            rect: [0.0, 0.0, 600.0, 40.0],
        },
    ];
    let g = [
        GoldObject {
            label: "Figure 1".into(),
            page: 2,
            rect: [12.0, 10.0, 110.0, 112.0],
        },
        GoldObject {
            label: "Table 1".into(),
            page: 3,
            rect: [0.0, 0.0, 10.0, 10.0],
        },
    ];
    let (s, right) = score_objects(&boxes, &g);
    assert_eq!((s.hits, s.found, s.labelled, right), (1, 2, 2, 1));
    assert_eq!(norm_label("FIGURE 4"), "Figure 4");
    assert!(
        Score::default().f1() > 0.99,
        "nothing to find and nothing found is perfect"
    );
}

// ---------------------------------------------------------------- running the engine

/// A paper's file name without its extension: its folder in a kept cache.
fn stem(paper: &str) -> String {
    paper.trim_end_matches(".pdf").to_string()
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct OneFile(PathBuf);
impl BlobAccess for OneFile {
    fn path_of(&self, _hash: &Hash) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn put(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        let hash = Hash::of(bytes);
        std::fs::write(self.0.with_extension(format!("{hash}.pdf")), bytes)?;
        Ok(BlobRef {
            hash,
            size: bytes.len() as u64,
            media_type,
        })
    }
}

async fn call<T: serde::de::DeserializeOwned>(bus: &Bus, name: &str, input: Value) -> T {
    let v = bus
        .call(Envelope::new(name, input))
        .await
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    serde_json::from_value(v).expect("output shape")
}

#[derive(Serialize)]
struct PaperScore {
    paper: String,
    layout_model: bool,
    references: Score,
    markers: Score,
    mentions: Score,
    /// Mentions of things not in this PDF, said so.
    missing: Score,
    objects: Score,
    objects_labelled_right: usize,
    /// Mentions the labels say are in the supplementary file or not in this PDF.
    mentions_missing_labelled: usize,
    /// Figure/table boxes the engine gave no label.
    unlabelled_objects: usize,
}

async fn score_paper(
    golden: &Golden,
    pdfium: Arc<dyn ep_document::Backend>,
    cache: &Path,
) -> Option<PaperScore> {
    let file = root().join(".fixtures/papers").join(&golden.paper);
    if !file.exists() {
        eprintln!(
            "skipped {}: not fetched (cargo xtask fetch-fixtures)",
            golden.paper
        );
        return None;
    }
    let doc = Document::new(Arc::new(OneFile(file.clone())), Some(pdfium), Some(cache)).unwrap();
    let mut layout_model = false;
    if let Some(dir) = std::env::var_os("EP_MODELS_DIR") {
        let dirs = vec![PathBuf::from(dir)];
        doc.load_page_models(&dirs).expect("models load");
        layout_model = ep_document::ModelSpec::present(&Document::model_specs()[0], &dirs);
    }
    let bus = Arc::new(Bus::default());
    doc.register(&bus).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let blob = BlobRef {
        hash: Hash::of(&bytes),
        size: bytes.len() as u64,
        media_type: MediaType::pdf(),
    };
    let _: Value = call(&bus, "document.prepare", json!({ "file": blob })).await;

    let refs: Vec<Reference> = call(&bus, "document.references", json!({ "file": blob })).await;
    let texts: Vec<String> = refs.iter().map(|r| r.text.clone()).collect();
    let (references, map) = match_references(&texts, &golden.reference);
    if std::env::var_os("EP_INTEL_DEBUG").is_some() {
        let known: std::collections::HashSet<u32> = map.keys().copied().collect();
        let extra: Vec<String> = refs
            .iter()
            .filter(|r| !known.contains(&r.index))
            .map(|r| {
                format!(
                    "p{} {:?}",
                    r.page,
                    r.text.chars().take(60).collect::<String>()
                )
            })
            .collect();
        if !extra.is_empty() {
            eprintln!("  extra entries: {}", extra.join(" · "));
        }
    }

    let (mut found_links, mut found_targets, mut boxes) = (Vec::new(), Vec::new(), Vec::new());
    let mut found_missing: Vec<(u32, String)> = Vec::new();
    let mut marker_text: HashMap<(u32, u32), String> = HashMap::new();
    let mut mention_text: HashMap<u32, String> = HashMap::new();
    let mut labels: HashMap<String, (ObjectKind, Option<String>)> = HashMap::new();
    for page in 1..=golden.pages {
        let objs: PageObjects = call(
            &bus,
            "document.objects",
            json!({ "file": blob, "page": page }),
        )
        .await;
        if std::env::var("EP_INTEL_DEBUG").as_deref() == Ok("2") {
            for o in &objs.objects {
                let r = o.rect;
                eprintln!(
                    "  p{page} {:?} {:?} [{:.0} {:.0} {:.0} {:.0}] {:?}",
                    o.kind,
                    o.label,
                    r.x0,
                    r.y0,
                    r.x1,
                    r.y1,
                    o.text
                        .as_deref()
                        .unwrap_or("")
                        .chars()
                        .take(40)
                        .collect::<String>()
                );
            }
        }
        for o in &objs.objects {
            labels.insert(o.id.clone(), (o.kind, o.label.clone()));
            if matches!(o.kind, ObjectKind::Figure | ObjectKind::Table) {
                boxes.push(Found {
                    page,
                    label: o.label.clone(),
                    rect: [o.rect.x0, o.rect.y0, o.rect.x1, o.rect.y1],
                });
            }
        }
    }
    for page in 1..=golden.pages {
        let markers: Vec<CitationMarker> = call(
            &bus,
            "document.citation_markers",
            json!({ "file": blob, "page": page }),
        )
        .await;
        for m in &markers {
            for e in &m.entries {
                // an entry the labels do not know counts as a wrong link
                found_links.push((page, map.get(e).copied().unwrap_or(0)));
                marker_text.insert((page, map.get(e).copied().unwrap_or(0)), m.text.clone());
            }
        }
        let mentions: Vec<Mention> = call(
            &bus,
            "document.mentions",
            json!({ "file": blob, "page": page }),
        )
        .await;
        if std::env::var("EP_INTEL_DEBUG").as_deref() == Ok("2") {
            let t: Vec<String> = mentions
                .iter()
                .map(|m| format!("{:?}{:?}", m.text, m.numbers))
                .collect();
            eprintln!("  p{page} mentions: {}", t.join(" "));
            let pt: serde_json::Value =
                call(&bus, "document.text", json!({ "file": blob, "page": page })).await;
            let text = pt["text"].as_str().unwrap_or("");
            if let Some(i) = text.find("13–16") {
                let from = text[..i].char_indices().rev().nth(400).map_or(0, |c| c.0);
                eprintln!("  text: {:?}", &text[from..i + 8]);
            }
        }
        for m in mentions.iter().filter(|m| {
            !matches!(
                format!("{:?}", m.kind).as_str(),
                "Section" | "Appendix" | "Statement" | "Algorithm"
            )
        }) {
            for t in &m.targets {
                if t.missing.is_some() {
                    let label = if format!("{:?}", m.kind) == "Supplementary" {
                        format!("Supplementary Data {}", t.number)
                    } else {
                        format!("{:?} {}", m.kind, t.number)
                    };
                    found_missing.push((page, label));
                    continue;
                }
                let target =
                    t.object
                        .as_ref()
                        .and_then(|o| labels.get(&o.id))
                        .and_then(|(kind, label)| {
                            matches!(
                                kind,
                                ObjectKind::Figure | ObjectKind::Table | ObjectKind::Equation
                            )
                            .then(|| label.as_deref().map(norm_label))
                            .flatten()
                        });
                mention_text.insert(page, m.text.clone());
                found_targets.push((
                    page,
                    target.unwrap_or_else(|| format!("(none: {})", m.text)),
                ));
            }
        }
    }
    let gold_links: Vec<(u32, u32)> = golden
        .marker
        .iter()
        .flat_map(|m| m.entries.iter().map(move |e| (m.page, *e)))
        .collect();
    let gold_targets: Vec<(u32, String)> = golden
        .mention
        .iter()
        .flat_map(|m| {
            m.targets
                .iter()
                .filter(|t| t.state == "found")
                .map(move |t| (m.page, t.label.clone()))
        })
        .collect();
    let gold_missing: Vec<(u32, String)> = golden
        .mention
        .iter()
        .flat_map(|m| {
            m.targets
                .iter()
                .filter(|t| t.state == "supplementary" || t.state == "not_in_paper")
                .map(move |t| {
                    let l = t
                        .label
                        .replace("Supplementary Figure ", "Figure S")
                        .replace("Supplementary Table ", "Table S");
                    (m.page, l)
                })
        })
        .collect();
    if std::env::var_os("EP_INTEL_DEBUG").is_some() {
        let show = |what: &str, extra: Vec<String>| {
            if !extra.is_empty() {
                eprintln!("  {what}: {}", extra.join(" · "));
            }
        };
        show(
            "extra links",
            minus(&found_links, &gold_links)
                .iter()
                .map(|(p, e)| {
                    format!(
                        "p{p} #{e} {:?}",
                        marker_text.get(&(*p, *e)).cloned().unwrap_or_default()
                    )
                })
                .collect(),
        );
        show(
            "missed links",
            minus(&gold_links, &found_links)
                .iter()
                .map(|(p, e)| format!("p{p} #{e}"))
                .collect(),
        );
        show(
            "extra targets",
            minus(&found_targets, &gold_targets)
                .iter()
                .map(|(p, l)| format!("p{p} {l}"))
                .collect(),
        );
        show(
            "missed targets",
            minus(&gold_targets, &found_targets)
                .iter()
                .map(|(p, l)| format!("p{p} {l}"))
                .collect(),
        );
        show(
            "missing differs",
            minus(&found_missing, &gold_missing)
                .iter()
                .chain(minus(&gold_missing, &found_missing).iter())
                .map(|(p, l)| format!("p{p} {l}"))
                .collect(),
        );
        let _ = &mention_text;
        let r = |x: [f32; 4]| format!("[{:.0} {:.0} {:.0} {:.0}]", x[0], x[1], x[2], x[3]);
        let extra: Vec<String> = boxes
            .iter()
            .filter(|f| {
                !golden
                    .object
                    .iter()
                    .any(|g| g.page == f.page && iou(f.rect, g.rect) >= 0.85)
            })
            .map(|f| {
                format!(
                    "p{} {} {}",
                    f.page,
                    f.label.as_deref().unwrap_or("-"),
                    r(f.rect)
                )
            })
            .collect();
        show("extra boxes", extra);
        let missed: Vec<String> = golden
            .object
            .iter()
            .filter(|g| {
                !boxes
                    .iter()
                    .any(|f| g.page == f.page && iou(f.rect, g.rect) >= 0.85)
            })
            .map(|g| {
                let near = boxes
                    .iter()
                    .filter(|f| f.page == g.page)
                    .map(|f| iou(f.rect, g.rect))
                    .fold(0.0_f32, f32::max);
                format!("p{} {} {} best {near:.2}", g.page, g.label, r(g.rect))
            })
            .collect();
        show("missed boxes", missed);
    }
    let (objects, objects_labelled_right) = score_objects(&boxes, &golden.object);
    Some(PaperScore {
        paper: golden.paper.clone(),
        layout_model,
        references,
        markers: overlap(&found_links, &gold_links),
        mentions: overlap(&found_targets, &gold_targets),
        missing: overlap(&found_missing, &gold_missing),
        objects,
        objects_labelled_right,
        mentions_missing_labelled: golden
            .mention
            .iter()
            .flat_map(|m| &m.targets)
            .filter(|t| t.state == "supplementary" || t.state == "not_in_paper")
            .count(),
        unlabelled_objects: boxes.iter().filter(|b| b.label.is_none()).count(),
    })
}

/// Scores every golden paper (or `EP_INTEL_PAPER`, a part of its file name) and writes
/// `target/intel-score.json`. Run with `cargo xtask intel-score`.
#[tokio::test]
#[ignore = "slow: runs the engine on the golden papers; cargo xtask intel-score"]
async fn intel_score() {
    let dir = root().join(".natives/pdfium/bin");
    assert!(
        dir.exists(),
        "PDFium not fetched (cargo xtask fetch-natives pdfium)"
    );
    let pdfium = ep_document::start_pdfium(&dir).expect("pdfium");
    let only = std::env::var("EP_INTEL_PAPER").ok();
    let mut files: Vec<PathBuf> = std::fs::read_dir(root().join("fixtures/golden/intel"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let mut papers = Vec::new();
    for f in files {
        let golden: Golden = toml::from_str(&std::fs::read_to_string(&f).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if only.as_deref().is_some_and(|o| !golden.paper.contains(o)) {
            continue;
        }
        // With `EP_INTEL_CACHE` the results kept there are used: the language model's link
        // corrections (`understanding` test `review_score`, `cargo xtask intel-score --review`).
        let temp = tempfile::tempdir().unwrap();
        let kept =
            std::env::var_os("EP_INTEL_CACHE").map(|d| PathBuf::from(d).join(stem(&golden.paper)));
        if let Some(k) = &kept {
            std::fs::create_dir_all(k).unwrap();
        }
        let cache = kept.as_deref().unwrap_or(temp.path());
        if let Some(s) = score_paper(&golden, pdfium.clone(), cache).await {
            papers.push(s);
        }
    }
    let total =
        |f: fn(&PaperScore) -> Score| papers.iter().map(f).fold(Score::default(), Score::add);
    let row = |name: &str, s: Score| {
        eprintln!(
            "  {name:<12} P {:>5.1}%  R {:>5.1}%  F1 {:>5.1}%   ({} of {} found, {} labelled)",
            100.0 * s.precision(),
            100.0 * s.recall(),
            100.0 * s.f1(),
            s.hits,
            s.found,
            s.labelled
        );
    };
    for p in &papers {
        eprintln!(
            "{}{}",
            p.paper,
            if p.layout_model {
                ""
            } else {
                "  (no layout model)"
            }
        );
        row("references", p.references);
        row("markers", p.markers);
        row("mentions", p.mentions);
        row("not in PDF", p.missing);
        row("objects", p.objects);
        eprintln!(
            "  boxes labelled right {} · unlabelled boxes {} · mentions of things not in the PDF {}",
            p.objects_labelled_right, p.unlabelled_objects, p.mentions_missing_labelled
        );
    }
    let all = json!({
        "papers": papers,
        "total": {
            "references": total(|p| p.references),
            "markers": total(|p| p.markers),
            "mentions": total(|p| p.mentions),
            "missing": total(|p| p.missing),
            "objects": total(|p| p.objects),
        }
    });
    eprintln!("all papers");
    row("references", total(|p| p.references));
    row("markers", total(|p| p.markers));
    row("mentions", total(|p| p.mentions));
    row("not in PDF", total(|p| p.missing));
    row("objects", total(|p| p.objects));
    let out = root()
        .join(std::env::var("EP_INTEL_OUT").unwrap_or_else(|_| "target/intel-score.json".into()));
    std::fs::write(&out, serde_json::to_string_pretty(&all).unwrap()).unwrap();
    eprintln!("written {}", out.display());
}
