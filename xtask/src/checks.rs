//! `cargo xtask check [--fast]`: the one list of the checks of a change. A release runs it first
//! (release.rs), CONTRIBUTING.md points here, and a test holds `.github/workflows/ci.yml` to it.
//!
//! All checks run, then those that failed are named. `--fast` leaves out what compiles the whole
//! workspace or needs the network's tools; `--full` (the default) is everything. The end-to-end
//! suites are not in the list: they need the built app (`cargo xtask release`).

use std::path::Path;
use std::process::Command;

/// One command to run.
pub struct Step {
    pub name: String,
    pub program: &'static str,
    pub args: Vec<String>,
}

impl Step {
    pub fn new(name: &str, program: &'static str, args: &str) -> Self {
        // pnpm is a script on Windows, which is not found by its bare name.
        let program = if program == "pnpm" && cfg!(windows) {
            "pnpm.cmd"
        } else {
            program
        };
        Self {
            name: name.into(),
            program,
            args: args.split_whitespace().map(str::to_string).collect(),
        }
    }
}

/// One check.
struct Check {
    name: &'static str,
    program: &'static str,
    args: &'static str,
    /// Part of `--fast`.
    fast: bool,
    /// The command as ci.yml runs it.
    #[cfg_attr(not(test), allow(dead_code))]
    ci: &'static str,
}

const fn check(
    name: &'static str,
    program: &'static str,
    args: &'static str,
    fast: bool,
    ci: &'static str,
) -> Check {
    Check {
        name,
        program,
        args,
        fast,
        ci,
    }
}

/// In the order they run: the interface is built first, because the Reader host embeds it.
const CHECKS: [Check; 13] = [
    check(
        "ui build",
        "pnpm",
        "--filter @quodpaper/reader-ui build",
        false,
        "pnpm --filter @quodpaper/reader-ui build",
    ),
    check(
        "format",
        "cargo",
        "fmt --all --check",
        true,
        "cargo fmt --all --check",
    ),
    check(
        "architecture",
        "cargo",
        "xtask arch-check",
        true,
        "cargo xtask arch-check",
    ),
    check(
        "practices",
        "cargo",
        "xtask practices",
        true,
        "cargo xtask practices",
    ),
    check(
        "schemas",
        "cargo",
        "xtask schema-check",
        false,
        "cargo xtask schema-check",
    ),
    check("licences", "cargo", "deny check", false, "cargo deny check"),
    check(
        "unused dependencies",
        "cargo",
        "machete",
        false,
        "cargo machete",
    ),
    check(
        "lint",
        "cargo",
        "clippy -q --workspace --all-targets -- -D warnings",
        false,
        "cargo clippy --workspace --all-targets -- -D warnings",
    ),
    check(
        "tests",
        "cargo",
        "test -q --workspace",
        false,
        "cargo nextest run --workspace --no-tests=warn",
    ),
    check(
        "ui types",
        "pnpm",
        "-r typecheck",
        true,
        "pnpm -r typecheck",
    ),
    check("ui style", "pnpm", "-r lint", true, "pnpm -r lint"),
    check("ui tests", "pnpm", "-r test", true, "pnpm -r test"),
    check(
        "e2e harness",
        "node",
        "--test e2e/tests/*.test.mjs",
        true,
        "node --test e2e/tests/*.test.mjs",
    ),
];

/// The checks as steps: all of them, or the fast ones.
pub fn steps(fast: bool) -> Vec<Step> {
    CHECKS
        .iter()
        .filter(|c| c.fast || !fast)
        .map(|c| Step::new(c.name, c.program, c.args))
        .collect()
}

/// The command of a step, without the variables cargo sets for this tool itself: a tool that finds
/// them thinks it was started by `cargo run` and reads its arguments differently.
pub fn command(s: &Step) -> Command {
    let mut c = Command::new(s.program);
    c.args(&s.args);
    for (k, _) in std::env::vars_os() {
        let own = k.to_str().is_some_and(|k| {
            k.starts_with("CARGO_PKG_")
                || k.starts_with("CARGO_MANIFEST_")
                || k == "CARGO_CRATE_NAME"
        });
        if own {
            c.env_remove(k);
        }
    }
    c
}

/// Run every step; the names of those that failed.
fn failed(steps: &[Step], mut run: impl FnMut(&Step) -> bool) -> Vec<&str> {
    steps
        .iter()
        .filter(|s| {
            println!("check: {} …", s.name);
            !run(s)
        })
        .map(|s| s.name.as_str())
        .collect()
}

/// The `check` command.
pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let fast = match args {
        [] => false,
        [a] if a == "--full" => false,
        [a] if a == "--fast" => true,
        _ => anyhow::bail!("usage: cargo xtask check [--fast|--full]"),
    };
    let steps = steps(fast);
    let failed = failed(&steps, |s| {
        command(s)
            .current_dir(root)
            .status()
            .inspect_err(|e| eprintln!("check: {}: {e}", s.program))
            .is_ok_and(|x| x.success())
    });
    anyhow::ensure!(
        failed.is_empty(),
        "check: {} of {} failed: {}",
        failed.len(),
        steps.len(),
        failed.join(", ")
    );
    println!("check: ok ({} checks)", steps.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ci_runs_every_check_of_the_list() {
        let ci = std::fs::read_to_string(crate::repo_root().join(".github/workflows/ci.yml"))
            .unwrap()
            .replace('\r', "");
        // The Windows job is the full one; the licences have their own, just before it.
        let from = ci.find("\n  licences:").unwrap();
        let job = &ci[from..ci.find("\n  linux:").unwrap()];
        for c in &CHECKS {
            let line = format!("run: {}", c.ci);
            assert!(job.lines().any(|l| l.trim() == line), "{}: {line}", c.name);
        }
    }

    #[test]
    fn every_check_runs_and_the_failed_ones_are_named() {
        let steps = steps(false);
        let mut ran = 0;
        let bad = failed(&steps, |s| {
            ran += 1;
            !(s.name == "format" || s.name == "tests")
        });
        assert_eq!(bad, ["format", "tests"]);
        assert_eq!(ran, CHECKS.len());
    }

    #[test]
    fn the_fast_checks_are_part_of_the_full_ones() {
        let all: Vec<String> = steps(false).into_iter().map(|s| s.name).collect();
        let fast = steps(true);
        assert!(fast.len() < all.len());
        assert!(fast.iter().all(|s| all.contains(&s.name)));
        assert!(!fast.iter().any(|s| s.name == "tests" || s.name == "lint"));
    }

    #[test]
    fn steps_do_not_see_the_variables_of_this_tool() {
        // Cargo sets them for a test as well.
        assert!(std::env::var_os("CARGO_PKG_NAME").is_some());
        let c = command(&Step::new("a", "cargo", "machete"));
        let removed = |name: &str| c.get_envs().any(|(k, v)| k == name && v.is_none());
        assert!(removed("CARGO_PKG_NAME") && removed("CARGO_MANIFEST_DIR"));
    }
}
