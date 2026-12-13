//! `cargo xtask intel-score [--review] [--paper <part of the file name>]` (plan-2026-12-12-m6-m8.md,
//! A0 and A6).
//!
//! Runs the ignored `intel_score` test of the document engine, which reads the hand-checked
//! labels in `fixtures/golden/intel/`, runs the engine on each paper and writes precision,
//! recall and F1 to `target/intel-score.json`. The layout model is used when `EP_MODELS_DIR`
//! is set (as for the engine's other tests); without it only text-derived boxes are scored.
//!
//! With `--review` the language model (`EP_LLM_DIR`) then reviews the links of each paper
//! (the understanding engine's ignored `review_score` test, times in `target/intel-review.json`),
//! the papers are scored again with its corrections (`target/intel-score-review.json`), and the
//! two are compared: the review must raise precision without lowering recall.

use std::path::Path;
use std::process::Command;

fn cargo() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
}

fn score(root: &Path, paper: Option<&str>, kept: Option<&Path>, out: &str) -> anyhow::Result<()> {
    let mut cmd = cargo();
    cmd.current_dir(root).args([
        "test",
        "-p",
        "ep-document",
        "--release",
        "--test",
        "intel_score",
        "--",
        "--ignored",
        "--nocapture",
        "intel_score",
    ]);
    cmd.env("EP_INTEL_OUT", out);
    if let Some(p) = paper {
        cmd.env("EP_INTEL_PAPER", p);
    }
    if let Some(k) = kept {
        cmd.env("EP_INTEL_CACHE", k);
    }
    anyhow::ensure!(cmd.status()?.success(), "intel-score failed");
    Ok(())
}

fn total(root: &Path, file: &str) -> anyhow::Result<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join(file))?)?;
    Ok(v["total"].clone())
}

fn ratio(s: &serde_json::Value, of: &str) -> f64 {
    let n = |k: &str| s[k].as_f64().unwrap_or(0.0);
    let d = n(of);
    if d == 0.0 { 1.0 } else { n("hits") / d }
}

pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let mut review = false;
    let mut paper = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--review" => review = true,
            "--paper" => paper = it.next().cloned(),
            _ => anyhow::bail!(
                "usage: cargo xtask intel-score [--review] [--paper <part of the file name>]"
            ),
        }
    }
    if std::env::var_os("EP_MODELS_DIR").is_none() {
        println!("note: EP_MODELS_DIR not set; figure and table boxes come from text only");
    }
    score(root, paper.as_deref(), None, "target/intel-score.json")?;
    if !review {
        return Ok(());
    }
    anyhow::ensure!(
        std::env::var_os("EP_LLM_DIR").is_some(),
        "--review needs EP_LLM_DIR (the language model's folder)"
    );
    let kept = root.join("target/intel-review-cache");
    std::fs::create_dir_all(&kept)?;
    let mut cmd = cargo();
    cmd.current_dir(root).args([
        "test",
        "-p",
        "ep-understanding",
        "--release",
        "--test",
        "review_score",
        "--",
        "--ignored",
        "--nocapture",
        "review_score",
    ]);
    cmd.env("EP_INTEL_CACHE", &kept);
    if let Some(p) = &paper {
        cmd.env("EP_INTEL_PAPER", p);
    }
    anyhow::ensure!(cmd.status()?.success(), "the review failed");
    score(
        root,
        paper.as_deref(),
        Some(&kept),
        "target/intel-score-review.json",
    )?;
    let (before, after) = (
        total(root, "target/intel-score.json")?,
        total(root, "target/intel-score-review.json")?,
    );
    println!("with the language model's review (precision / recall, before -> after):");
    let mut worse = false;
    for k in ["references", "markers", "mentions"] {
        let (b, a) = (&before[k], &after[k]);
        let (bp, br, ap, ar) = (
            ratio(b, "found"),
            ratio(b, "labelled"),
            ratio(a, "found"),
            ratio(a, "labelled"),
        );
        worse |= ar + 1e-9 < br;
        println!(
            "  {k:<11} P {:>5.1}% -> {:>5.1}%   R {:>5.1}% -> {:>5.1}%",
            100.0 * bp,
            100.0 * ap,
            100.0 * br,
            100.0 * ar
        );
    }
    if worse {
        println!("recall went down with the review");
    }
    Ok(())
}
