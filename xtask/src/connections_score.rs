//! `cargo xtask connections-score [--methods <json>] [--pairs <json>]` (connections-2026-12-16.md
//! §12, plan-2026-12-12-m6-m8.md §8b E0).
//!
//! Compares what the Connections engine found with the golden sets in
//! `fixtures/golden/connections/`:
//! - `methods.toml`: relations between method names across fields. The engine's relations are
//!   read from `target/connections-methods.json`
//!   (`{ "relations": [{ "a", "b", "relation", "quotes": [{ "text", "found" }] }] }`).
//!   Printed: precision and recall of the relations, and whether every quote shown was found.
//! - `pairs.toml`: expected edges between fixture papers, and pairs that must not connect. The
//!   engine's edges are read from `target/connections-pairs.json`
//!   (`{ "edges": [{ "a", "b", "type", "confidence" }] }`). Printed: precision@5 per paper, the
//!   edge type accuracy and the pairs that connect but must not.
//!
//! A missing file counts as an engine that found nothing, so the scorer runs before the engine
//! exists (every golden item a miss). The result goes to `target/connections-score.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

/// How `a` stands to `b` in a method pair.
pub const RELATIONS: [&str; 4] = [
    "equivalent",
    "special_case_of",
    "generalisation_of",
    "variant_of",
];

/// Edge types (connections-2026-12-16.md §10.3), and `none` for pairs that must not connect.
pub const EDGE_TYPES: [&str; 11] = [
    "same_equation",
    "same_method_other_names",
    "same_method",
    "special_case",
    "method_applied_to_problem",
    "same_problem",
    "cross_field_analogy",
    "shared_data",
    "shared_source",
    "related",
    "none",
];

/// Papers looked at per paper for precision@k.
const TOP: usize = 5;

#[derive(Debug, Deserialize)]
pub struct MethodName {
    pub name: String,
    pub field: String,
}

#[derive(Debug, Deserialize)]
pub struct MethodPair {
    pub a: MethodName,
    pub b: MethodName,
    pub relation: String,
}

#[derive(Debug, Deserialize)]
pub struct Methods {
    pub pair: Vec<MethodPair>,
}

#[derive(Debug, Deserialize)]
pub struct PaperPair {
    pub a: String,
    pub b: String,
    pub expect: String,
    #[serde(default)]
    pub also: Vec<String>,
    #[serde(default)]
    pub pending: Option<String>,
    pub why: String,
}

#[derive(Debug, Deserialize)]
pub struct Pairs {
    pub pair: Vec<PaperPair>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Quote {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub found: bool,
}

#[derive(Debug, Deserialize)]
pub struct FoundRelation {
    pub a: String,
    pub b: String,
    pub relation: String,
    #[serde(default)]
    pub quotes: Vec<Quote>,
}

#[derive(Debug, Default, Deserialize)]
pub struct FoundMethods {
    #[serde(default)]
    pub relations: Vec<FoundRelation>,
}

#[derive(Debug, Deserialize)]
pub struct Edge {
    pub a: String,
    pub b: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub confidence: f64,
}

#[derive(Debug, Default, Deserialize)]
pub struct FoundPairs {
    #[serde(default)]
    pub edges: Vec<Edge>,
}

/// A name as compared: lower case (also beyond ASCII: "LOÈVE" is "loève"), dashes and spaces
/// made one.
fn key(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            '–' | '—' | '‐' | '-' | '_' => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The relation of `b` to `a`, given that of `a` to `b`.
fn flipped(relation: &str) -> &str {
    match relation {
        "special_case_of" => "generalisation_of",
        "generalisation_of" => "special_case_of",
        r => r,
    }
}

/// One relation in an order that does not depend on how it was written.
fn canonical(a: &str, b: &str, relation: &str) -> (String, String, String) {
    let (ka, kb) = (key(a), key(b));
    if ka <= kb {
        (ka, kb, relation.to_owned())
    } else {
        (kb, ka, flipped(relation).to_owned())
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct MethodScore {
    pub labelled: usize,
    /// Relations found between two names of the golden set.
    pub found: usize,
    pub hits: usize,
    pub quotes: usize,
    pub quotes_found: usize,
}

pub fn score_methods(golden: &Methods, found: &FoundMethods) -> MethodScore {
    let want: BTreeSet<_> = golden
        .pair
        .iter()
        .map(|p| canonical(&p.a.name, &p.b.name, &p.relation))
        .collect();
    let names: BTreeSet<String> = golden
        .pair
        .iter()
        .flat_map(|p| [key(&p.a.name), key(&p.b.name)])
        .collect();
    let mut seen = BTreeSet::new();
    let mut s = MethodScore {
        labelled: want.len(),
        ..MethodScore::default()
    };
    for r in &found.relations {
        s.quotes += r.quotes.len();
        s.quotes_found += r
            .quotes
            .iter()
            .filter(|q| q.found && !q.text.is_empty())
            .count();
        if !names.contains(&key(&r.a)) || !names.contains(&key(&r.b)) {
            continue;
        }
        let c = canonical(&r.a, &r.b, &r.relation);
        if !seen.insert(c.clone()) {
            continue;
        }
        s.found += 1;
        if want.contains(&c) {
            s.hits += 1;
        }
    }
    s
}

#[derive(Debug, Default, PartialEq)]
pub struct PairScore {
    /// Precision@5 for each paper of a scored pair (0 when the engine gave it no edge).
    pub precision_at_5: BTreeMap<String, f64>,
    /// Scored pairs (not pending), and those whose strongest edge has a right type.
    pub pairs: usize,
    pub typed_right: usize,
    /// Pairs that must not connect but do.
    pub wrongly_connected: Vec<String>,
    pub pending: usize,
}

/// `n / d` (counts here are far below 2^52, so the conversion is exact).
#[allow(clippy::cast_precision_loss)]
fn share(n: usize, d: usize) -> f64 {
    n as f64 / d as f64
}

fn unordered(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_owned(), b.to_owned())
    } else {
        (b.to_owned(), a.to_owned())
    }
}

pub fn score_pairs(golden: &Pairs, found: &FoundPairs) -> PairScore {
    let mut s = PairScore::default();
    // The strongest edge of each pair the engine found.
    let mut strongest: BTreeMap<(String, String), &Edge> = BTreeMap::new();
    for e in &found.edges {
        let k = unordered(&e.a, &e.b);
        if strongest
            .get(&k)
            .is_none_or(|o| e.confidence > o.confidence)
        {
            strongest.insert(k, e);
        }
    }
    let mut relevant: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for p in &golden.pair {
        if p.pending.is_some() {
            s.pending += 1;
            continue;
        }
        s.pairs += 1;
        let edge = strongest
            .get(&unordered(&p.a, &p.b))
            .filter(|e| e.kind != "none");
        if p.expect == "none" {
            match edge {
                None => s.typed_right += 1,
                Some(e) => s
                    .wrongly_connected
                    .push(format!("{} ↔ {} ({})", p.a, p.b, e.kind)),
            }
            continue;
        }
        relevant.entry(&p.a).or_default().insert(&p.b);
        relevant.entry(&p.b).or_default().insert(&p.a);
        if edge.is_some_and(|e| e.kind == p.expect || p.also.contains(&e.kind)) {
            s.typed_right += 1;
        }
    }
    for (paper, others) in &relevant {
        let mut mine: Vec<(&str, f64)> = strongest
            .iter()
            .filter(|(_, e)| e.kind != "none")
            .filter_map(|((a, b), e)| {
                if a == paper {
                    Some((b.as_str(), e.confidence))
                } else if b == paper {
                    Some((a.as_str(), e.confidence))
                } else {
                    None
                }
            })
            .collect();
        mine.sort_by(|x, y| y.1.total_cmp(&x.1));
        mine.truncate(TOP);
        let p = if mine.is_empty() {
            0.0
        } else {
            share(
                mine.iter().filter(|(o, _)| others.contains(o)).count(),
                mine.len(),
            )
        };
        s.precision_at_5.insert((*paper).to_owned(), p);
    }
    s
}

/// What is wrong with the golden sets: unknown relations or types, papers not in the fixture
/// list, a pair given twice.
pub fn check_golden(methods: &Methods, pairs: &Pairs, fixtures: &BTreeSet<String>) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut seen = BTreeSet::new();
    for p in &methods.pair {
        if !RELATIONS.contains(&p.relation.as_str()) {
            wrong.push(format!("methods: unknown relation {}", p.relation));
        }
        if p.a.field.trim().is_empty() || p.b.field.trim().is_empty() {
            wrong.push(format!(
                "methods: {} / {} without a field",
                p.a.name, p.b.name
            ));
        }
        if !seen.insert(unordered(&key(&p.a.name), &key(&p.b.name))) {
            wrong.push(format!("methods: {} / {} twice", p.a.name, p.b.name));
        }
    }
    let mut seen = BTreeSet::new();
    for p in &pairs.pair {
        for t in std::iter::once(&p.expect).chain(&p.also) {
            if !EDGE_TYPES.contains(&t.as_str()) {
                wrong.push(format!("pairs: unknown edge type {t}"));
            }
        }
        if p.why.trim().is_empty() {
            wrong.push(format!("pairs: {} ↔ {} without why", p.a, p.b));
        }
        if p.pending.is_none() {
            for f in [&p.a, &p.b] {
                if !fixtures.contains(f) {
                    wrong.push(format!("pairs: {f} is not in fixtures/papers.toml"));
                }
            }
        }
        if !seen.insert(unordered(&p.a, &p.b)) {
            wrong.push(format!("pairs: {} ↔ {} twice", p.a, p.b));
        }
    }
    wrong
}

#[derive(Deserialize)]
struct FixtureList {
    paper: Vec<FixturePaper>,
}

#[derive(Deserialize)]
struct FixturePaper {
    file: String,
}

pub fn load_golden(root: &Path) -> anyhow::Result<(Methods, Pairs, BTreeSet<String>)> {
    let dir = root.join("fixtures/golden/connections");
    let methods: Methods = toml::from_str(&std::fs::read_to_string(dir.join("methods.toml"))?)?;
    let pairs: Pairs = toml::from_str(&std::fs::read_to_string(dir.join("pairs.toml"))?)?;
    let list: FixtureList =
        toml::from_str(&std::fs::read_to_string(root.join("fixtures/papers.toml"))?)?;
    Ok((
        methods,
        pairs,
        list.paper.into_iter().map(|p| p.file).collect(),
    ))
}

/// A file of the engine's results, or nothing found when there is none yet.
fn read_found<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> anyhow::Result<(T, bool)> {
    if !path.exists() {
        return Ok((T::default(), false));
    }
    Ok((serde_json::from_str(&std::fs::read_to_string(path)?)?, true))
}

fn pct(n: usize, d: usize) -> f64 {
    if d == 0 { 0.0 } else { 100.0 * share(n, d) }
}

pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let mut methods_file = root.join("target/connections-methods.json");
    let mut pairs_file = root.join("target/connections-pairs.json");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (a.as_str(), it.next()) {
            ("--methods", Some(f)) => methods_file = f.into(),
            ("--pairs", Some(f)) => pairs_file = f.into(),
            _ => anyhow::bail!(
                "usage: cargo xtask connections-score [--methods <json>] [--pairs <json>]"
            ),
        }
    }
    let (methods, pairs, fixtures) = load_golden(root)?;
    let wrong = check_golden(&methods, &pairs, &fixtures);
    anyhow::ensure!(wrong.is_empty(), "golden sets: {}", wrong.join("; "));
    let (found_methods, had_methods) = read_found::<FoundMethods>(&methods_file)?;
    let (found_pairs, had_pairs) = read_found::<FoundPairs>(&pairs_file)?;
    if !had_methods || !had_pairs {
        println!(
            "note: no engine results yet ({}); every golden item counts as a miss",
            if had_methods {
                pairs_file.display()
            } else {
                methods_file.display()
            }
        );
    }
    let m = score_methods(&methods, &found_methods);
    let p = score_pairs(&pairs, &found_pairs);
    println!(
        "methods: {} labelled, {} found, {} right   P {:>5.1}%  R {:>5.1}%   quotes found {}/{}",
        m.labelled,
        m.found,
        m.hits,
        pct(m.hits, m.found),
        pct(m.hits, m.labelled),
        m.quotes_found,
        m.quotes
    );
    let mean = if p.precision_at_5.is_empty() {
        0.0
    } else {
        p.precision_at_5.values().sum::<f64>() / share(p.precision_at_5.len(), 1)
    };
    println!(
        "pairs:   {} scored ({} pending a download)   type right {}/{} ({:.1}%)   mean P@5 {:.1}%",
        p.pairs,
        p.pending,
        p.typed_right,
        p.pairs,
        pct(p.typed_right, p.pairs),
        100.0 * mean
    );
    for (paper, v) in &p.precision_at_5 {
        println!("  P@5 {:>5.1}%  {paper}", 100.0 * v);
    }
    for w in &p.wrongly_connected {
        println!("  connected but must not: {w}");
    }
    let out = serde_json::json!({
        "methods": { "labelled": m.labelled, "found": m.found, "hits": m.hits, "quotes": m.quotes, "quotes_found": m.quotes_found },
        "pairs": { "scored": p.pairs, "pending": p.pending, "typed_right": p.typed_right, "precision_at_5": p.precision_at_5, "mean_precision_at_5": mean, "wrongly_connected": p.wrongly_connected },
    });
    std::fs::create_dir_all(root.join("target"))?;
    std::fs::write(
        root.join("target/connections-score.json"),
        serde_json::to_string_pretty(&out)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        crate::repo_root()
    }

    #[test]
    fn connections_golden_sets_are_consistent() {
        let (methods, pairs, fixtures) = load_golden(&root()).unwrap();
        assert!(
            methods.pair.len() >= 10,
            "the design lists ten method groups"
        );
        assert!(
            pairs.pair.iter().any(|p| p.expect == "none"),
            "pairs that must not connect"
        );
        assert_eq!(
            check_golden(&methods, &pairs, &fixtures),
            Vec::<String>::new()
        );
    }

    #[test]
    fn connections_score_without_an_engine_is_all_misses() {
        let (methods, pairs, _) = load_golden(&root()).unwrap();
        let m = score_methods(&methods, &FoundMethods::default());
        assert_eq!((m.found, m.hits), (0, 0));
        assert_eq!(m.labelled, methods.pair.len());
        let p = score_pairs(&pairs, &FoundPairs::default());
        assert!(p.precision_at_5.values().all(|v| *v == 0.0));
        // Only the pairs that must not connect are right when nothing connects.
        let none = pairs
            .pair
            .iter()
            .filter(|x| x.pending.is_none() && x.expect == "none")
            .count();
        assert_eq!(p.typed_right, none);
        let pending = pairs.pair.iter().filter(|x| x.pending.is_some()).count();
        assert_eq!(p.pending, pending);
    }

    #[test]
    fn connections_score_counts_relations_in_either_order() {
        let (methods, _, _) = load_golden(&root()).unwrap();
        // The golden relations written backwards (special case read as generalisation), plus
        // one wrong relation and one between names the set does not know.
        let mut relations: Vec<FoundRelation> = methods
            .pair
            .iter()
            .map(|p| FoundRelation {
                a: p.b.name.to_uppercase(),
                b: p.a.name.clone(),
                relation: flipped(&p.relation).to_owned(),
                quotes: vec![Quote {
                    text: "q".into(),
                    found: true,
                }],
            })
            .collect();
        relations.push(FoundRelation {
            a: "kriging".into(),
            b: "panel method".into(),
            relation: "equivalent".into(),
            quotes: vec![Quote {
                text: "q".into(),
                found: false,
            }],
        });
        relations.push(FoundRelation {
            a: "kriging".into(),
            b: "some method".into(),
            relation: "equivalent".into(),
            quotes: vec![],
        });
        let m = score_methods(&methods, &FoundMethods { relations });
        assert_eq!(m.hits, methods.pair.len());
        assert_eq!(m.found, methods.pair.len() + 1);
        assert_eq!(
            (m.quotes, m.quotes_found),
            (methods.pair.len() + 1, methods.pair.len())
        );
    }

    #[test]
    fn connections_score_takes_the_strongest_edge_and_the_top_five() {
        let pairs = Pairs {
            pair: vec![
                PaperPair {
                    a: "a".into(),
                    b: "b".into(),
                    expect: "same_method".into(),
                    also: vec!["same_problem".into()],
                    pending: None,
                    why: "w".into(),
                },
                PaperPair {
                    a: "a".into(),
                    b: "c".into(),
                    expect: "none".into(),
                    also: vec![],
                    pending: None,
                    why: "w".into(),
                },
            ],
        };
        let edge = |a: &str, b: &str, kind: &str, confidence| Edge {
            a: a.into(),
            b: b.into(),
            kind: kind.into(),
            confidence,
        };
        let found = FoundPairs {
            edges: vec![
                edge("b", "a", "related", 0.2),
                edge("a", "b", "same_problem", 0.9),
                edge("a", "c", "related", 0.5),
            ],
        };
        let s = score_pairs(&pairs, &found);
        assert_eq!(
            s.typed_right, 1,
            "a-b typed right, a-c connected but must not"
        );
        assert_eq!(s.wrongly_connected.len(), 1);
        assert_eq!(s.precision_at_5["a"], 0.5);
        assert_eq!(s.precision_at_5["b"], 1.0);
    }
}
