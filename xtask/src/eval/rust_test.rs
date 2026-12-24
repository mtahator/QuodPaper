//! Sets that an ignored Rust test measures with the real models: the test is run and its summary
//! lines are read. A test that skips itself prints none, and the set is not measured.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use super::golden::{self, Papers};
use super::{Measured, Options, Outcome, Set};

/// One such set.
pub struct RustTest {
    pub name: &'static str,
    pub package: &'static str,
    /// The test file (`--test`) and the test.
    pub file: &'static str,
    pub test: &'static str,
    /// Variables without which the test skips itself.
    pub needs: &'static [&'static str],
    /// The golden file whose papers must be there.
    pub golden: Option<&'static str>,
    /// Variables that narrow the test to part of the set.
    pub narrows: &'static [&'static str],
    /// The format string of the test's summary line, as its source has it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub line: &'static str,
    /// The figures of one line of output, if it is a summary line.
    pub figures: fn(&str) -> Vec<(String, f64)>,
}

/// `golden_chat.rs`: answers on the fixture papers with the real model.
pub const CHAT: RustTest = RustTest {
    name: "chat",
    package: "ep-knowledge",
    file: "golden_chat",
    test: "golden_answers_with_the_real_model",
    needs: &["EP_LLM_DIR"],
    golden: Some("fixtures/golden/chat/questions.toml"),
    narrows: &["EP_GOLDEN_PAPER"],
    line: "golden chat with the model: cites the page {cites_page:.2}, expected words {has_words:.2}, cannot answer {cannot:.2}",
    figures: chat_figures,
};

/// `golden.rs` of the understanding engine: explain a selection, an equation, an object.
pub const EXPLAIN: RustTest = RustTest {
    name: "explain",
    package: "ep-understanding",
    file: "golden",
    test: "the_golden_set",
    needs: &["EP_MODELS_DIR", "EP_LLM_DIR"],
    golden: Some("fixtures/golden/explain.toml"),
    narrows: &["EP_GOLDEN_PAPER", "EP_GOLDEN_KIND"],
    line: "{kind}: {right}/{all}, {} ms each",
    figures: explain_figures,
};

/// `judges.rs`: the narrow judges against hand labels kept outside this repository (ADR-018).
pub const JUDGES: RustTest = RustTest {
    name: "judges",
    package: "ep-knowledge",
    file: "judges",
    test: "judges_agree_with_the_labels",
    needs: &["EP_LLM_DIR", "EP_QUALITY_DIR"],
    golden: None,
    narrows: &[],
    line: "{judge}: {agree}/{} agree",
    figures: judge_figures,
};

fn chat_figures(line: &str) -> Vec<(String, f64)> {
    let Some(rest) = line.strip_prefix("golden chat with the model: ") else {
        return vec![];
    };
    rest.split(", ")
        .filter_map(|part| {
            let (name, value) = part.rsplit_once(' ')?;
            let value: f64 = value.parse().ok().filter(|v: &f64| v.is_finite())?;
            Some((name.replace(' ', "_"), value))
        })
        .collect()
}

/// `name: right/all<end>`.
fn share_line(line: &str, end: &str) -> Vec<(String, f64)> {
    let read = || {
        let (name, rest) = line.strip_suffix(end)?.split_once(": ")?;
        let (right, rest) = rest.split_once('/')?;
        let all: usize = rest.split(',').next()?.parse().ok()?;
        let right: usize = right.parse().ok()?;
        (all > 0).then(|| (name.to_string(), super::score::share(right, all)))
    };
    read().into_iter().collect()
}

fn explain_figures(line: &str) -> Vec<(String, f64)> {
    share_line(line, " ms each")
}

fn judge_figures(line: &str) -> Vec<(String, f64)> {
    share_line(line, " agree")
}

impl RustTest {
    /// Why the test would skip itself, if it would.
    fn lacks(&self, root: &Path) -> anyhow::Result<Option<String>> {
        let unset: Vec<&str> = self
            .needs
            .iter()
            .copied()
            .filter(|v| std::env::var_os(v).is_none())
            .collect();
        if !unset.is_empty() {
            return Ok(Some(format!("not set: {}", unset.join(", "))));
        }
        if let Some(file) = self.golden {
            let papers: Papers = golden::read(root, file)?;
            let missing = golden::missing(root, papers.names());
            if !missing.is_empty() {
                return Ok(Some(golden::not_fetched(&missing)));
            }
        }
        Ok(None)
    }
}

impl Set for RustTest {
    fn name(&self) -> &'static str {
        self.name
    }

    fn measure(&self, root: &Path, options: &Options) -> anyhow::Result<Outcome> {
        if let Some(why) = self.lacks(root)? {
            return Ok(Outcome::NotMeasured(why));
        }
        let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        cmd.current_dir(root)
            .args(["test", "-p", self.package, "--release", "--test", self.file])
            .args(["--", "--ignored", "--nocapture", "--exact", self.test])
            .stdout(Stdio::piped());
        if let Some(p) = &options.paper {
            cmd.env("EP_GOLDEN_PAPER", p);
        }
        let mut child = cmd.spawn()?;
        let mut metrics = BTreeMap::new();
        if let Some(out) = child.stdout.take() {
            for line in BufReader::new(out).split(b'\n') {
                let line = String::from_utf8_lossy(&line?).trim_end().to_string();
                println!("{line}");
                metrics.extend((self.figures)(&line));
            }
        }
        let passed = child.wait()?.success();
        if metrics.is_empty() {
            anyhow::ensure!(passed, "{} failed before it scored anything", self.test);
            return Ok(Outcome::NotMeasured(format!(
                "{} printed no figure",
                self.test
            )));
        }
        let narrowed = self
            .narrows
            .iter()
            .find(|v| std::env::var_os(v).is_some())
            .copied()
            .or(options.paper.as_ref().map(|_| "--paper"));
        Ok(Outcome::Measured(Measured {
            metrics,
            partial: narrowed.map(|v| format!("narrowed by {v}")),
            failed: (!passed)
                .then(|| format!("{} did not pass its floors", self.test))
                .into_iter()
                .collect(),
            ..Measured::default()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tests_still_print_the_lines_that_are_read() {
        let root = crate::repo_root();
        for set in [&CHAT, &EXPLAIN, &JUDGES] {
            let engine = set.package.trim_start_matches("ep-");
            let file = root.join(format!("engines/{engine}/facade/tests/{}.rs", set.file));
            let source = std::fs::read_to_string(&file).unwrap();
            assert!(
                source.contains(&format!("async fn {}()", set.test)),
                "{}",
                set.name
            );
            assert!(source.contains(set.line), "{}: {}", set.name, set.line);
            if let Some(g) = set.golden {
                let papers: Papers = golden::read(&root, g).unwrap();
                assert!(papers.names().next().is_some(), "{g} names no paper");
            }
        }
    }

    #[test]
    fn a_summary_line_is_read() {
        assert_eq!(
            chat_figures(
                "golden chat with the model: cites the page 0.90, expected words 0.75, cannot answer 1.00"
            ),
            [
                ("cites_the_page".to_string(), 0.9),
                ("expected_words".to_string(), 0.75),
                ("cannot_answer".to_string(), 1.0),
            ]
        );
        assert_eq!(
            explain_figures("equation: 3/4, 1200 ms each"),
            [("equation".to_string(), 0.75)]
        );
        assert_eq!(
            judge_figures("is_definition: 9/10 agree"),
            [("is_definition".to_string(), 0.9)]
        );
        for other in [
            "ok   equation a.pdf p.1",
            "judges agree with the labels: 0.85",
        ] {
            assert_eq!(explain_figures(other), []);
            assert_eq!(judge_figures(other), []);
        }
    }
}
