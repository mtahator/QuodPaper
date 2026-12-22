//! The set `intel` (plan-2026-12-12-m6-m8.md, A0 and A6): references, citation markers, mentions
//! and figure and table boxes against the hand-checked labels in `fixtures/golden/intel/`.
//!
//! Runs the ignored `intel_score` test of the document engine, which runs the engine on each paper
//! and writes the counts to `target/intel-score.json`. The layout model is used when
//! `EP_MODELS_DIR` is set (as for the engine's other tests); without it only text-derived boxes are
//! scored.
//!
//! `cargo xtask intel-score [--review] [--paper <part of the file name>]` is `eval intel` that
//! allows missing papers. With `--review` the language model (`EP_LLM_DIR`) then reviews the links
//! of each paper (the understanding engine's ignored `review_score` test, times in
//! `target/intel-review.json`), the papers are scored again with its corrections
//! (`target/intel-score-review.json`), and the two are compared: the review must raise precision
//! without lowering recall.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use super::golden::{self, Papers};
use super::score::{Score, percent, share};
use super::{Measured, Options, Outcome, Set};

/// The measures: the name in the test's output, and the one shown.
const MEASURES: [(&str, &str); 5] = [
    ("references", "references"),
    ("markers", "markers"),
    ("mentions", "mentions"),
    ("missing", "not in PDF"),
    ("objects", "objects"),
];

/// The set.
pub struct Intel;

fn cargo() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
}

fn run_test(
    root: &Path,
    paper: Option<&str>,
    kept: Option<&Path>,
    out: &str,
) -> anyhow::Result<Value> {
    // Never read the figures of an earlier run.
    let _ = std::fs::remove_file(root.join(out));
    let mut cmd = cargo();
    cmd.current_dir(root)
        .args([
            "test",
            "-p",
            "ep-document",
            "--release",
            "--test",
            "intel_score",
        ])
        .args(["--", "--ignored", "--nocapture", "intel_score"]);
    cmd.env("EP_INTEL_OUT", out);
    if let Some(p) = paper {
        cmd.env("EP_INTEL_PAPER", p);
    }
    if let Some(k) = kept {
        cmd.env("EP_INTEL_CACHE", k);
    }
    anyhow::ensure!(cmd.status()?.success(), "the intel_score test failed");
    Ok(serde_json::from_str(&std::fs::read_to_string(
        root.join(out),
    )?)?)
}

/// The counts of one measure in a total or a paper.
fn counts(of: &Value, measure: &str) -> anyhow::Result<Score> {
    Ok(serde_json::from_value(of[measure].clone())?)
}

/// The figures of the test's output.
fn figures(result: &Value) -> anyhow::Result<BTreeMap<String, f64>> {
    let total = &result["total"];
    let mut metrics = BTreeMap::new();
    for (key, _) in MEASURES {
        let s = counts(total, key)?;
        println!(
            "  {key:<12} P {}  R {}  F1 {}   ({} of {} found, {} labelled)",
            percent(s.precision()),
            percent(s.recall()),
            percent(s.f1()),
            s.hits,
            s.found,
            s.expected
        );
        for (name, v) in [
            ("precision", s.precision()),
            ("recall", s.recall()),
            ("f1", s.f1()),
        ] {
            if let Some(v) = v {
                metrics.insert(format!("{key}.{name}"), v);
            }
        }
    }
    // Of the boxes found, those that carry the right label.
    let papers = result["papers"].as_array().map_or(&[][..], Vec::as_slice);
    let right: u64 = papers
        .iter()
        .filter_map(|p| p["objects_labelled_right"].as_u64())
        .sum();
    let hits = counts(total, "objects")?.hits;
    if hits > 0 {
        metrics.insert(
            "objects.labelled_right".into(),
            share(usize::try_from(right)?, hits),
        );
    }
    Ok(metrics)
}

/// Score again with the language model's review, and say what it changed.
fn review(root: &Path, paper: Option<&str>, before: &Value) -> anyhow::Result<()> {
    anyhow::ensure!(
        std::env::var_os("EP_LLM_DIR").is_some(),
        "--review needs EP_LLM_DIR (the language model's folder)"
    );
    let kept = root.join("target/intel-review-cache");
    std::fs::create_dir_all(&kept)?;
    let mut cmd = cargo();
    cmd.current_dir(root)
        .args([
            "test",
            "-p",
            "ep-understanding",
            "--release",
            "--test",
            "review_score",
        ])
        .args(["--", "--ignored", "--nocapture", "review_score"]);
    cmd.env("EP_INTEL_CACHE", &kept);
    if let Some(p) = paper {
        cmd.env("EP_INTEL_PAPER", p);
    }
    anyhow::ensure!(cmd.status()?.success(), "the review failed");
    let after = run_test(root, paper, Some(&kept), "target/intel-score-review.json")?;
    println!("with the language model's review (precision / recall, before -> after):");
    let mut worse = false;
    for k in ["references", "markers", "mentions"] {
        let (b, a) = (counts(&before["total"], k)?, counts(&after["total"], k)?);
        worse |= matches!((b.recall(), a.recall()), (Some(b), Some(a)) if a + 1e-9 < b);
        println!(
            "  {k:<11} P {} -> {}   R {} -> {}",
            percent(b.precision()),
            percent(a.precision()),
            percent(b.recall()),
            percent(a.recall())
        );
    }
    if worse {
        println!("recall went down with the review");
    }
    Ok(())
}

impl Set for Intel {
    fn name(&self) -> &'static str {
        "intel"
    }

    fn measure(&self, root: &Path, options: &Options) -> anyhow::Result<Outcome> {
        let paper = options.paper.as_deref();
        let labelled: Vec<String> = golden::read_all::<Papers>(root, "fixtures/golden/intel")?
            .into_iter()
            .flat_map(Papers::names)
            .collect();
        let chosen: Vec<String> = labelled
            .iter()
            .filter(|p| paper.is_none_or(|o| p.contains(o)))
            .cloned()
            .collect();
        let missing = golden::missing(root, chosen.clone());
        if chosen.len() == missing.len() {
            let why = if chosen.is_empty() {
                "no labelled paper has that name".into()
            } else {
                golden::not_fetched(&missing)
            };
            return Ok(Outcome::NotMeasured(why));
        }
        if !root.join(".natives/pdfium/bin").exists() {
            return Ok(Outcome::NotMeasured(
                "PDFium not fetched (cargo xtask fetch-natives pdfium)".into(),
            ));
        }
        let model = std::env::var_os("EP_MODELS_DIR").is_some();
        if !model {
            println!("note: EP_MODELS_DIR not set; figure and table boxes come from text only");
        }
        let result = run_test(root, paper, None, "target/intel-score.json")?;
        let metrics = figures(&result)?;
        if options.review {
            review(root, paper, &result)?;
        }
        let loaded = result["papers"]
            .as_array()
            .is_some_and(|p| p.iter().all(|p| p["layout_model"] == true));
        let partial = if !missing.is_empty() {
            Some(golden::not_fetched(&missing))
        } else if chosen.len() < labelled.len() {
            Some("narrowed by --paper".into())
        } else {
            None
        };
        Ok(Outcome::Measured(Measured {
            metrics,
            conditions: [("layout_model".to_string(), loaded.to_string())].into(),
            partial,
            failed: vec![],
            detail: result,
        }))
    }
}

/// The `intel-score` command: `eval intel`, missing papers allowed.
pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let mut options = Options {
        allow_missing: true,
        ..Options::default()
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--review" => options.review = true,
            "--paper" => options.paper = it.next().cloned(),
            _ => anyhow::bail!(
                "usage: cargo xtask intel-score [--review] [--paper <part of the file name>]"
            ),
        }
    }
    super::run_sets(root, &[&Intel], &options)
}
