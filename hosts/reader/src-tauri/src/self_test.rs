//! `--self-test <pdf>` (plan 2026-12-12 C11): start the engines, add a paper to the library, prepare
//! it, and exit — 0 when every stage finished or was skipped, 1 otherwise. CI runs it on each
//! system (on Linux under `xvfb-run`) to show the build starts and its native libraries load.
//! Point `EP_DATA_DIR` at an empty folder so the user's library is not touched.

use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{Bus, Envelope};
use ep_document::Document;
use serde_json::{Value, json};

/// The PDF after `--self-test`, if the flag is given.
#[must_use]
pub fn arg(args: &[String]) -> Option<String> {
    let at = args.iter().position(|a| a == "--self-test")?;
    args.get(at + 1).filter(|a| !a.starts_with("--")).cloned()
}

async fn call(bus: &Bus, c: &str, i: Value) -> anyhow::Result<Value> {
    bus.call(Envelope::new(c, i))
        .await
        .map_err(|e| anyhow::anyhow!("{c}: {e:?}"))
}

/// Run it; the exit code.
///
/// # Errors
/// A command failed.
pub async fn run(
    bus: &Arc<Bus>,
    document: &Document,
    models: &[PathBuf],
    pdf: &str,
) -> anyhow::Result<i32> {
    // The app loads them when a page needs them; here each one is tried.
    let loaded = document.load_page_models(models);
    println!(
        "models     {}",
        loaded.as_ref().map_or_else(String::as_str, |()| "ok")
    );
    call(bus, "workspace.open_default_library", Value::Null).await?;
    let added = call(bus, "workspace.add_file", json!({ "path": pdf })).await?;
    let file = added["paper"]["file"].clone();
    let p = call(bus, "document.prepare", json!({ "file": file })).await?;
    let stages = p["stages"].as_array().cloned().unwrap_or_default();
    let mut ok = loaded.is_ok() && !stages.is_empty();
    for s in &stages {
        let status = s["status"].as_str().unwrap_or("?");
        println!(
            "{:<10} {status:<8} {}/{} {}",
            s["stage"].as_str().unwrap_or("?"),
            s["done"],
            s["total"],
            s["note"].as_str().unwrap_or("")
        );
        ok &= matches!(status, "done" | "skipped");
    }
    let text = call(bus, "document.text", json!({ "file": file, "page": 1 })).await?;
    let words = text["text"]
        .as_str()
        .unwrap_or("")
        .split_whitespace()
        .count();
    println!("page 1: {words} words");
    ok &= words > 0;
    println!(
        "{}",
        if ok {
            "self-test: ok"
        } else {
            "self-test: FAILED"
        }
    );
    Ok(i32::from(!ok))
}

#[cfg(test)]
mod tests {
    use super::arg;

    #[test]
    fn the_flag_names_a_pdf() {
        let a = |v: &[&str]| arg(&v.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(a(&["app", "--self-test", "x.pdf"]), Some("x.pdf".into()));
        assert_eq!(a(&["app", "--self-test"]), None);
        assert_eq!(a(&["app", "--self-test", "--other"]), None);
        assert_eq!(a(&["app", "x.pdf"]), None);
    }
}
