//! What is written once is not written again (part of `cargo xtask arch-check`): asking a model goes
//! through `ep-inference-client`, and the helpers of `ep-text` have no second copy. A copy that
//! differs on purpose says so in the lines above it: `// own copy: <why>`. And a contract's document and
//! code name one version.

use std::path::{Path, PathBuf};

/// Something with one home.
struct Rule {
    /// Written like this anywhere else, it is a second copy (white space left out).
    written: &'static [&'static str],
    /// Where it may be written.
    home: &'static str,
    /// What to use.
    instead: &'static str,
}

const RULES: [Rule; 8] = [
    Rule {
        written: &["\"inference.complete\"", "commands::COMPLETE"],
        home: "engines/inference/",
        instead: "`ep_inference_client::Model`",
    },
    Rule {
        written: &["split_whitespace().collect::<Vec<_>>().join(\" \")"],
        home: "foundation/text/",
        instead: "`ep_text::squash`",
    },
    Rule {
        written: &["fnsentences(text:&str)", "fnsentences(s:&str)"],
        home: "foundation/text/",
        instead: "`ep_text::sentences`",
    },
    Rule {
        written: &["fnclean_doi(", "fnclean_arxiv("],
        home: "foundation/text/",
        instead: "`ep_text::ids`",
    },
    Rule {
        written: &["fnfailed(kind:&str"],
        home: "foundation/bus/",
        instead: "`CommandError::failed`",
    },
    Rule {
        written: &["\"knowledge.sensitivity\""],
        home: "engines/inference/client/",
        instead: "`ep_inference_client::Model::mark_papers`",
    },
    Rule {
        written: &["span==0"],
        home: "engines/document/",
        instead: "`Table::texts` of the Document contract",
    },
    Rule {
        written: &["\"table\"|\"tables\""],
        home: "foundation/text/",
        instead: "`ep_text::tables::named`",
    },
];

/// Lines above a copy in which its reason may stand.
const ABOVE: usize = 6;

/// The second copies in one file.
fn copies(path: &str, text: &str) -> Vec<String> {
    // The file without white space, and the line each byte of that is on.
    let mut bare = String::new();
    let mut line_of = vec![];
    let lines: Vec<&str> = text.lines().collect();
    for (n, line) in lines.iter().enumerate() {
        let code = line.trim_start();
        // Tests at the end of a file may write things out.
        if code == "#[cfg(test)]" {
            break;
        }
        if code.starts_with("//") {
            continue;
        }
        for c in line.chars().filter(|c| !c.is_whitespace()) {
            bare.push(c);
            line_of.resize(bare.len(), n);
        }
    }
    let mut out = vec![];
    for rule in RULES.iter().filter(|r| !path.starts_with(r.home)) {
        for written in rule.written {
            let written: String = written.split_whitespace().collect();
            for (at, _) in bare.match_indices(&written) {
                let n = line_of[at];
                let excused = lines[n.saturating_sub(ABOVE)..=n]
                    .iter()
                    .any(|l| l.contains("own copy: "));
                if !excused {
                    out.push(format!(
                        "{path}:{} has its own copy of what {} does; use it, or say why not (`// own copy: …`)",
                        n + 1,
                        rule.instead
                    ));
                }
            }
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            // Tests write out what they expect.
            let name = e.file_name();
            if name != "tests" && name != "target" && name != "node_modules" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// The first `Version: 1.2.3` or `VERSION: &str = "1.2.3"` of a text.
fn version(text: &str) -> Option<&str> {
    text.lines().find_map(|l| {
        let rest = l
            .strip_prefix("Version: ")
            .or_else(|| l.trim_start().strip_prefix("pub const VERSION: &str = \""))?;
        rest.split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .next()
    })
}

/// A contract has one version: its document and its code say the same.
fn versions(root: &Path) -> Vec<String> {
    let mut out = vec![];
    for e in std::fs::read_dir(root.join("engines"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let read = |f: &str| std::fs::read_to_string(e.path().join(f)).unwrap_or_default();
        let (doc, code) = (read("CONTRACT.md"), read("contract/src/lib.rs"));
        if version(&doc) != version(&code) {
            out.push(format!(
                "engines/{}: CONTRACT.md is version {}, its code {}",
                e.file_name().to_string_lossy(),
                version(&doc).unwrap_or("?"),
                version(&code).unwrap_or("?"),
            ));
        }
    }
    out.sort();
    out
}

/// Every second copy in the engines, the hosts and the foundation.
pub fn check(root: &Path) -> Vec<String> {
    let mut files = vec![];
    for dir in ["engines", "hosts", "foundation"] {
        rust_files(&root.join(dir), &mut files);
    }
    files.sort();
    let mut out = versions(root);
    for f in files {
        let path = f
            .strip_prefix(root)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        match std::fs::read_to_string(&f) {
            Ok(text) => out.extend(copies(&path, &text)),
            Err(e) => out.push(format!("{path}: {e}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const COPY: &str = "fn one(s: &str) -> String {\n    s.split_whitespace()\n        .collect::<Vec<_>>()\n        .join(\" \")\n}\n";

    #[test]
    fn a_second_copy_is_found_under_any_name_and_layout() {
        let found = copies("engines/a/core/src/lib.rs", COPY);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].starts_with("engines/a/core/src/lib.rs:2 "),
            "{found:?}"
        );
        assert_eq!(copies("foundation/text/src/lib.rs", COPY).len(), 0);
        let ask = "x.call(cx, \"inference.complete\", v)";
        assert_eq!(copies("engines/a/facade/src/lib.rs", ask).len(), 1);
        assert_eq!(copies("engines/inference/client/src/lib.rs", ask).len(), 0);
    }

    #[test]
    fn a_copy_with_a_reason_and_one_in_a_test_are_fine() {
        let why = format!("// own copy: keeps line ends.\n{COPY}");
        assert_eq!(copies("engines/a/core/src/lib.rs", &why).len(), 0);
        let test = format!("#[cfg(test)]\nmod tests {{\n{COPY}}}\n");
        assert_eq!(copies("engines/a/core/src/lib.rs", &test).len(), 0);
    }

    #[test]
    fn a_version_is_read_from_a_document_and_from_code() {
        assert_eq!(
            version("# A\n\nVersion: 0.9.1      Stability: x"),
            Some("0.9.1")
        );
        assert_eq!(
            version("pub const VERSION: &str = \"0.9.0\";"),
            Some("0.9.0")
        );
        assert_eq!(version("none"), None);
    }

    #[test]
    fn there_are_no_second_copies() {
        assert_eq!(check(&crate::repo_root()).join("\n"), "");
    }
}
