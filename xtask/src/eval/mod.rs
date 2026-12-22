//! `cargo xtask eval [<set>…] [--save-baseline] [--allow-missing] [--paper <part of a name>]`:
//! the one way quality is measured.
//!
//! A **set** holds engine results against a golden set (`fixtures/golden/`). Each run writes
//! `target/eval/<set>.json` and compares its figures with `fixtures/golden/baseline/<set>.toml`:
//! a figure below the baseline by more than the tolerance fails the command, and so does a set
//! that could not be measured (a paper, model or result file missing; `--allow-missing` lets that
//! pass) or was measured only in part. Without a baseline the figures are only reported.
//!
//! **Adding a set** (for example numbers in tables):
//! 1. its golden file under `fixtures/golden/`;
//! 2. if a Rust test measures it (ignored, printing one summary line per figure), one
//!    [`rust_test::RustTest`] entry in `rust_test.rs`; otherwise a type that implements [`Set`],
//!    building its [`Measured::metrics`] with [`Score`](score::Score);
//! 3. its name in [`SETS`];
//! 4. a first baseline from a real run: `cargo xtask eval <set> --save-baseline`.

pub mod baseline;
pub mod connections;
pub mod golden;
pub mod intel;
pub mod rust_test;
pub mod score;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// What the command line asks of the sets.
#[derive(Debug, Default)]
pub struct Options {
    pub save_baseline: bool,
    pub allow_missing: bool,
    /// Only golden papers whose file name holds this.
    pub paper: Option<String>,
    /// `intel`: also score with the language model's review of the links.
    pub review: bool,
    /// `connections`: result files other than those of `target/`.
    pub methods: Option<PathBuf>,
    pub pairs: Option<PathBuf>,
}

/// The figures of one run of a set.
#[derive(Debug, Default)]
pub struct Measured {
    /// Name → value in 0..=1, higher is better. A figure with no value (n/a) is left out.
    pub metrics: BTreeMap<String, f64>,
    /// What the figures depend on.
    pub conditions: BTreeMap<String, String>,
    /// Why this is not the whole set; such a run is not compared and not saved.
    pub partial: Option<String>,
    /// Floors of the set itself that were not reached.
    pub failed: Vec<String>,
    /// Everything counted, for the report.
    pub detail: Value,
}

/// A run of a set.
#[derive(Debug)]
pub enum Outcome {
    Measured(Measured),
    /// Why nothing could be measured.
    NotMeasured(String),
}

/// A golden set and how it is measured.
pub trait Set: Sync {
    fn name(&self) -> &'static str;
    /// Measure it, printing what a person wants to read.
    fn measure(&self, root: &Path, options: &Options) -> anyhow::Result<Outcome>;
}

/// Every set, in the order they run.
pub const SETS: [&dyn Set; 5] = [
    &intel::Intel,
    &connections::Connections,
    &rust_test::CHAT,
    &rust_test::EXPLAIN,
    &rust_test::JUDGES,
];

/// How a set came out, and its report.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Passed,
    /// Worse than the baseline, or below a floor of the set.
    Failed,
    NotMeasured,
}

/// Judge one outcome against the set's baseline, save a baseline if asked, write the report.
pub fn judge(
    root: &Path,
    set: &str,
    outcome: Outcome,
    options: &Options,
) -> anyhow::Result<Verdict> {
    let (verdict, report, say) = match outcome {
        Outcome::NotMeasured(why) => (
            Verdict::NotMeasured,
            json!({ "set": set, "status": "not_measured", "reason": why }),
            format!("not measured: {why}"),
        ),
        Outcome::Measured(m) => {
            let mut say = String::new();
            let mut regressions = Vec::new();
            let mut verdict = Verdict::Passed;
            let status = if let Some(why) = &m.partial {
                verdict = Verdict::NotMeasured;
                let _ = write!(say, "not measured as a whole, not compared: {why}");
                "partial"
            } else if options.save_baseline && m.failed.is_empty() {
                let file = baseline::save(root, set, m.conditions.clone(), m.metrics.clone())?;
                let _ = write!(say, "baseline written: {}", file.display());
                "measured"
            } else {
                match baseline::load(root, set)? {
                    None => {
                        say.push_str("no baseline yet (--save-baseline writes one)");
                        "measured"
                    }
                    Some(b) => {
                        let other = b.other_conditions(&m.conditions);
                        if other.is_empty() {
                            regressions = b.regressions(&m.metrics);
                            if regressions.is_empty() {
                                say.push_str("no worse than the baseline");
                            }
                            "measured"
                        } else {
                            verdict = Verdict::NotMeasured;
                            let _ = write!(say, "not compared: {}", other.join("; "));
                            "other_conditions"
                        }
                    }
                }
            };
            for r in &regressions {
                let _ = write!(say, "\n  worse: {r}");
            }
            for f in &m.failed {
                let _ = write!(say, "\n  failed: {f}");
            }
            if !regressions.is_empty() || !m.failed.is_empty() {
                verdict = Verdict::Failed;
            }
            let report = json!({
                "set": set,
                "status": status,
                "reason": m.partial,
                "conditions": m.conditions,
                "metrics": m.metrics,
                "regressions": regressions,
                "failed": m.failed,
                "detail": m.detail,
            });
            (verdict, report, say)
        }
    };
    let dir = root.join("target/eval");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{set}.json")),
        serde_json::to_string_pretty(&report)?,
    )?;
    println!("eval {set}: {}", say.trim_start());
    Ok(verdict)
}

/// Run these sets; an error when one failed, or was not measured and that is not allowed.
pub fn run_sets(root: &Path, sets: &[&dyn Set], options: &Options) -> anyhow::Result<()> {
    let mut wrong = Vec::new();
    for set in sets {
        let name = set.name();
        println!("eval {name} …");
        let verdict = set
            .measure(root, options)
            .and_then(|o| judge(root, name, o, options));
        match verdict {
            Ok(Verdict::Passed) => {}
            Ok(Verdict::Failed) => wrong.push(format!("{name} failed")),
            Ok(Verdict::NotMeasured) if options.allow_missing => {}
            Ok(Verdict::NotMeasured) => wrong.push(format!("{name} not measured")),
            Err(e) => {
                println!("eval {name}: {e:#}");
                wrong.push(format!("{name} failed"));
            }
        }
    }
    anyhow::ensure!(wrong.is_empty(), "eval: {}", wrong.join(", "));
    Ok(())
}

const USAGE: &str = "usage: cargo xtask eval [<set>…] [--save-baseline] [--allow-missing] [--paper <part of a name>]";

/// The sets named and the options given.
fn parse(args: &[String]) -> anyhow::Result<(Vec<&'static dyn Set>, Options)> {
    let mut options = Options::default();
    let mut sets: Vec<&'static dyn Set> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--save-baseline" => options.save_baseline = true,
            "--allow-missing" => options.allow_missing = true,
            "--paper" => {
                let part = it.next().ok_or_else(|| anyhow::anyhow!(USAGE))?;
                options.paper = Some(part.clone());
            }
            name => {
                let set = SETS.into_iter().find(|s| s.name() == name).ok_or_else(|| {
                    let names: Vec<&str> = SETS.iter().map(|s| s.name()).collect();
                    anyhow::anyhow!("no set {name:?} (there are: {})\n{USAGE}", names.join(", "))
                })?;
                sets.push(set);
            }
        }
    }
    if sets.is_empty() {
        sets = SETS.to_vec();
    }
    Ok((sets, options))
}

/// The `eval` command.
pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let (sets, options) = parse(args)?;
    run_sets(root, &sets, &options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(precision: f64) -> Outcome {
        Outcome::Measured(Measured {
            metrics: [("x.precision".to_string(), precision)].into(),
            conditions: [("model".to_string(), "yes".to_string())].into(),
            ..Measured::default()
        })
    }

    fn report(root: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(root.join("target/eval/s.json")).unwrap())
            .unwrap()
    }

    #[test]
    fn a_figure_below_its_baseline_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (root, check) = (dir.path(), Options::default());
        let save = Options {
            save_baseline: true,
            ..Options::default()
        };
        assert_eq!(
            judge(root, "s", measured(0.9), &save).unwrap(),
            Verdict::Passed
        );
        let at = |v| judge(root, "s", measured(v), &check).unwrap();
        assert_eq!(at(0.897), Verdict::Passed, "within the tolerance");
        assert_eq!(at(0.95), Verdict::Passed);
        assert_eq!(at(0.8), Verdict::Failed);
        assert_eq!(report(root)["regressions"].as_array().unwrap().len(), 1);
        // A figure that is gone is a regression too.
        let none = Outcome::Measured(Measured {
            conditions: [("model".to_string(), "yes".to_string())].into(),
            ..Measured::default()
        });
        assert_eq!(judge(root, "s", none, &check).unwrap(), Verdict::Failed);
    }

    #[test]
    fn what_was_not_measured_is_said_and_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let save = Options {
            save_baseline: true,
            ..Options::default()
        };
        let none = Outcome::NotMeasured("no paper".into());
        assert_eq!(judge(root, "s", none, &save).unwrap(), Verdict::NotMeasured);
        assert_eq!(report(root)["status"], "not_measured");
        let part = Outcome::Measured(Measured {
            metrics: [("x".to_string(), 1.0)].into(),
            partial: Some("one paper of two".into()),
            ..Measured::default()
        });
        assert_eq!(judge(root, "s", part, &save).unwrap(), Verdict::NotMeasured);
        assert_eq!(baseline::load(root, "s").unwrap(), None);
    }

    #[test]
    fn figures_of_other_conditions_are_not_compared() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        baseline::save(
            root,
            "s",
            [("model".to_string(), "no".to_string())].into(),
            [("x.precision".to_string(), 0.1)].into(),
        )
        .unwrap();
        let verdict = judge(root, "s", measured(0.9), &Options::default()).unwrap();
        assert_eq!(verdict, Verdict::NotMeasured);
    }

    struct Gone;
    impl Set for Gone {
        fn name(&self) -> &'static str {
            "gone"
        }
        fn measure(&self, _: &Path, _: &Options) -> anyhow::Result<Outcome> {
            Ok(Outcome::NotMeasured("nothing here".into()))
        }
    }

    #[test]
    fn a_set_that_was_not_measured_fails_the_command_unless_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let mut options = Options::default();
        assert!(run_sets(dir.path(), &[&Gone], &options).is_err());
        options.allow_missing = true;
        assert!(run_sets(dir.path(), &[&Gone], &options).is_ok());
    }

    #[test]
    fn a_set_is_chosen_by_name() {
        let args = |a: &[&str]| a.iter().map(ToString::to_string).collect::<Vec<_>>();
        let names = |a: &[&str]| -> Vec<&str> {
            parse(&args(a))
                .unwrap()
                .0
                .iter()
                .map(|s| s.name())
                .collect()
        };
        assert_eq!(
            names(&[]),
            ["intel", "connections", "chat", "explain", "judges"]
        );
        assert_eq!(names(&["connections", "--save-baseline"]), ["connections"]);
        assert!(parse(&args(&["nothing"])).is_err());
    }
}
