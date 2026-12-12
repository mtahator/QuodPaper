//! `cargo xtask intel-score [--paper <part of the file name>]` (plan-2026-12-12-m6-m8.md, A0).
//!
//! Runs the ignored `intel_score` test of the document engine, which reads the hand-checked
//! labels in `fixtures/golden/intel/`, runs the engine on each paper and writes precision,
//! recall and F1 to `target/intel-score.json`. The layout model is used when `EP_MODELS_DIR`
//! is set (as for the engine's other tests); without it only text-derived boxes are scored.

use std::path::Path;
use std::process::Command;

pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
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
    match args {
        [] => {}
        [flag, paper] if flag == "--paper" => {
            cmd.env("EP_INTEL_PAPER", paper);
        }
        _ => anyhow::bail!("usage: cargo xtask intel-score [--paper <part of the file name>]"),
    }
    if std::env::var_os("EP_MODELS_DIR").is_none() {
        println!("note: EP_MODELS_DIR not set; figure and table boxes come from text only");
    }
    let status = cmd.status()?;
    anyhow::ensure!(status.success(), "intel-score failed");
    Ok(())
}
