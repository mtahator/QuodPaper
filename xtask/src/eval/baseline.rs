//! The committed figures a set is held to: `fixtures/golden/baseline/<set>.toml`, written by
//! `cargo xtask eval <set> --save-baseline` from a real run, never by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

/// How far below its baseline a figure may be.
const TOLERANCE: f64 = 0.005;

/// The baseline of a set.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Baseline {
    pub tolerance: f64,
    /// What the figures depend on (a model, which papers): only the same may be compared.
    #[serde(default)]
    pub conditions: BTreeMap<String, String>,
    /// Higher is better, for every one.
    pub metrics: BTreeMap<String, f64>,
}

fn path(root: &Path, set: &str) -> PathBuf {
    root.join(format!("fixtures/golden/baseline/{set}.toml"))
}

/// The baseline of a set, if one was saved.
pub fn load(root: &Path, set: &str) -> anyhow::Result<Option<Baseline>> {
    let file = path(root, set);
    if !file.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&file)?;
    Ok(Some(
        toml::from_str(&text).with_context(|| file.display().to_string())?,
    ))
}

/// Save these figures as the baseline; a tolerance set before is kept.
pub fn save(
    root: &Path,
    set: &str,
    conditions: BTreeMap<String, String>,
    metrics: BTreeMap<String, f64>,
) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(!metrics.is_empty(), "no figure to save");
    let tolerance = load(root, set)?.map_or(TOLERANCE, |b| b.tolerance);
    let file = path(root, set);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string(&Baseline {
        tolerance,
        conditions,
        metrics,
    })?;
    std::fs::write(
        &file,
        format!("# Written by `cargo xtask eval {set} --save-baseline`.\n{text}"),
    )?;
    Ok(file)
}

impl Baseline {
    /// The conditions that differ from those of a run.
    pub fn other_conditions(&self, run: &BTreeMap<String, String>) -> Vec<String> {
        self.conditions
            .iter()
            .filter(|(k, v)| run.get(*k) != Some(v))
            .map(|(k, v)| {
                let now = run.get(k).map_or("unknown", String::as_str);
                format!("{k} is {now}, the baseline was measured with {v}")
            })
            .collect()
    }

    /// The figures that are worse than the baseline allows, or gone.
    pub fn regressions(&self, run: &BTreeMap<String, f64>) -> Vec<String> {
        self.metrics
            .iter()
            .filter_map(|(k, was)| match run.get(k) {
                None => Some(format!("{k}: no value now, the baseline has {was:.4}")),
                Some(now) if *now < was - self.tolerance - 1e-9 => {
                    Some(format!("{k}: {now:.4}, the baseline has {was:.4}"))
                }
                Some(_) => None,
            })
            .collect()
    }
}
