//! `cargo xtask tools`: the archive with the command line and the MCP server that goes beside the
//! installers of a release (docs/design/install-2026-12-22.md §4), in `target/tools/`.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::Context;

use crate::{natives, vc_runtime};

/// Files of the archive for a system (`std::env::consts::OS`): where each one comes from, and its
/// name in it.
fn contents(os: &str) -> Vec<(String, String)> {
    let same = |from: &str, to: &str| (from.to_string(), to.to_string());
    let mut v = vec![
        same("hosts/cli/TOOLS.md", "README.md"),
        same("LICENSE", "LICENSE"),
        same("NOTICE", "NOTICE"),
        same(".natives/pdfium/LICENSE", "licenses/pdfium-LICENSE.txt"),
    ];
    if os == "windows" {
        v.push(same("target/release/ep.exe", "ep.exe"));
        v.push(same("target/release/ep-mcp.exe", "ep-mcp.exe"));
        v.push(same(".natives/pdfium/bin/pdfium.dll", "pdfium.dll"));
        v.push(same(
            ".natives/vc-runtime/vcruntime140.dll",
            "vcruntime140.dll",
        ));
    } else {
        v.push(same("target/release/ep", "ep"));
        v.push(same("target/release/ep-mcp", "ep-mcp"));
        let pdfium = if os == "macos" {
            "libpdfium.dylib"
        } else {
            "libpdfium.so"
        };
        v.push(same(&format!(".natives/pdfium/lib/{pdfium}"), pdfium));
    }
    v
}

/// The `tools` command.
pub fn run(root: &Path) -> anyhow::Result<()> {
    let built = Command::new("cargo")
        .args(["build", "--release", "-p", "ep-cli", "-p", "ep-mcp"])
        .current_dir(root)
        .status()?;
    anyhow::ensure!(built.success(), "tools: the build failed");
    let conf = fs::read_to_string(root.join("hosts/reader/src-tauri/tauri.conf.json"))?;
    let conf: serde_json::Value = serde_json::from_str(&conf)?;
    let part = |k: &str| {
        conf[k]
            .as_str()
            .with_context(|| format!("tauri.conf.json: {k}"))
    };
    let name = format!(
        "{}-tools_{}_{}",
        part("productName")?,
        part("version")?,
        natives::this_os()
    );
    let out = root.join("target/tools");
    let folder = out.join(&name);
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    for (from, to) in contents(std::env::consts::OS) {
        let to = folder.join(to);
        fs::create_dir_all(to.parent().context("no folder")?)?;
        fs::copy(root.join(&from), to).with_context(|| from.clone())?;
    }
    if cfg!(windows) {
        vc_runtime::check(&[folder.to_string_lossy().into_owned()])?;
    }
    // Windows' own tar writes a zip when the name says so.
    let (archive, how) = if cfg!(windows) {
        (format!("{name}.zip"), "-acf")
    } else {
        (format!("{name}.tar.gz"), "-czf")
    };
    let tar = if cfg!(windows) {
        "C:/Windows/System32/tar.exe"
    } else {
        "tar"
    };
    let packed = Command::new(tar)
        .args([how, &archive, &name])
        .current_dir(&out)
        .status()?;
    anyhow::ensure!(packed.success(), "tools: the archive was not written");
    println!("tools: target/tools/{archive}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_come_with_what_they_load() {
        for (os, needs) in [
            ("windows", ["ep.exe", "ep-mcp.exe", "pdfium.dll"]),
            ("linux", ["ep", "ep-mcp", "libpdfium.so"]),
            ("macos", ["ep", "ep-mcp", "libpdfium.dylib"]),
        ] {
            let names: Vec<String> = contents(os).into_iter().map(|(_, to)| to).collect();
            for n in needs.into_iter().chain(["README.md", "LICENSE"]) {
                assert!(names.iter().any(|x| x == n), "{n}");
            }
        }
    }
}
