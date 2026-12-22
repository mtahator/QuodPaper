//! `cargo xtask release`: every check, in order; the installer only after the last one
//! (docs/best-practices.md, *release*). The report goes to `target/release-report.md`.
//!
//! `--from <step>` continues at a step after a fix of the machine (not of the code).

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use crate::checks::{self, Step, command};
use crate::practices;

/// The built app, as this computer names a program.
fn app() -> String {
    format!(
        "target/release/quodpaper-reader{}",
        std::env::consts::EXE_SUFFIX
    )
}

/// Every step of a release, in order: the checks (checks.rs), the app, the suites, the installer.
pub fn steps(root: &Path) -> Vec<Step> {
    let mut v = checks::steps(false);
    v.push(Step::new(
        "app",
        "pnpm",
        "--filter @quodpaper/reader-host tauri build --no-bundle",
    ));
    for s in practices::suites(root) {
        v.push(Step {
            name: format!("e2e {s}"),
            program: "node",
            args: vec![
                format!("e2e/{s}.mjs"),
                app(),
                "target/release-check".into(),
                "target/release-check/out".into(),
            ],
        });
    }
    v.push(Step::new(
        "installer",
        "pnpm",
        "--filter @quodpaper/reader-host tauri build",
    ));
    v
}

/// Run the steps until one fails; the report and whether all passed.
pub fn run_steps(steps: &[Step], mut run: impl FnMut(&Step) -> bool) -> (String, bool) {
    let mut report = String::from("| Step | Result | Time |\n|---|---|---|\n");
    for s in steps {
        println!("release: {} …", s.name);
        let t = Instant::now();
        let ok = run(s);
        let secs = t.elapsed().as_secs();
        let result = if ok { "passed" } else { "**failed**" };
        let _ = writeln!(report, "| {} | {result} | {secs} s |", s.name);
        if !ok {
            return (report, false);
        }
    }
    (report, true)
}

fn git(root: &Path, args: &[&str]) -> anyhow::Result<String> {
    let out = Command::new("git").args(args).current_dir(root).output()?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The `release` command.
pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let dirty = git(root, &["status", "--porcelain"])?;
    anyhow::ensure!(
        dirty.is_empty(),
        "commit first: an installer is only built from committed code\n{dirty}"
    );
    let commit = git(root, &["rev-parse", "--short", "HEAD"])?;
    let mut steps = steps(root);
    if let [flag, from] = args
        && flag == "--from"
    {
        let i = steps
            .iter()
            .position(|s| &s.name == from)
            .ok_or_else(|| anyhow::anyhow!("no step {from:?}"))?;
        steps.drain(..i);
    }
    let (table, ok) = run_steps(&steps, |s| {
        command(s)
            .current_dir(root)
            .status()
            .is_ok_and(|x| x.success())
    });
    std::fs::write(
        root.join("target/release-report.md"),
        format!("# Release check of {commit}\n\n{table}"),
    )?;
    println!("{table}");
    anyhow::ensure!(
        ok,
        "release: stopped; no installer was built (target/release-report.md)"
    );
    println!("release: ok, commit {commit}; the installer is in target/release/bundle/nsis");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_stops_at_the_first_failure() {
        let steps = [
            Step::new("a", "x", ""),
            Step::new("b", "x", ""),
            Step::new("installer", "x", ""),
        ];
        let mut ran = vec![];
        let (report, ok) = run_steps(&steps, |s| {
            ran.push(s.name.clone());
            s.name != "b"
        });
        assert!(!ok);
        assert_eq!(ran, ["a", "b"], "no installer after a failure");
        assert!(report.contains("| b | **failed** |"));
    }

    #[test]
    fn a_release_runs_no_tool_as_a_suite_and_the_app_of_this_computer() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let steps = steps(&root);
        assert!(!steps.iter().any(|s| s.name == "e2e connections-fixtures"));
        let reader = steps.iter().find(|s| s.name == "e2e reader").unwrap();
        let app = format!(
            "target/release/quodpaper-reader{}",
            std::env::consts::EXE_SUFFIX
        );
        assert_eq!(reader.args[1], app);
    }

    #[test]
    fn every_suite_is_part_of_a_release() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let names: Vec<String> = steps(&root).into_iter().map(|s| s.name).collect();
        for s in practices::suites(&root) {
            assert!(names.contains(&format!("e2e {s}")), "{s}");
        }
        for check in checks::steps(false) {
            assert!(names.contains(&check.name), "{}", check.name);
        }
        assert_eq!(names.last().map(String::as_str), Some("installer"));
    }
}
