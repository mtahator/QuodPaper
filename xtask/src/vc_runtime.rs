//! The Visual C++ runtime of an installed app (docs/design/install-2026-12-22.md §1, §3).
//!
//! `fetch-natives vc-runtime` copies its libraries from the Visual Studio that builds the app into
//! `.natives/vc-runtime/`; nothing is downloaded. `package-check <folder>` reads an installed app
//! and refuses it when a program or library names one of these libraries and it is not there: on
//! the computer that built the app they are always in System32, so the fault is not seen there.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Context;

/// The name given to `fetch-natives`.
pub const NAME: &str = "vc-runtime";
/// What ONNX Runtime and llama.cpp ask for.
const FILES: [&str; 4] = [
    "msvcp140.dll",
    "msvcp140_1.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
];
/// How the names of the runtime's libraries begin.
const FAMILIES: [&str; 4] = ["msvcp140", "vcruntime140", "concrt140", "vcomp140"];
/// How they end.
const DLL: &str = ".dll";

/// Copy the runtime into `.natives/vc-runtime/`, and once more into its `llama/`: the app and
/// llama-server are programs in two folders, and the bundler packs a file in one place only.
pub fn fetch(root: &Path) -> anyhow::Result<()> {
    let from = redist()?;
    let to = root.join(".natives").join(NAME);
    for to in [to.join("llama"), to] {
        fs::create_dir_all(&to)?;
        for f in FILES {
            fs::copy(from.join(f), to.join(f))
                .with_context(|| format!("{f} in {}", from.display()))?;
        }
    }
    println!("ok  {NAME} (from {})", from.display());
    Ok(())
}

/// The newest `VC\Redist\MSVC\<version>\x64\Microsoft.VC*.CRT` of the newest Visual Studio.
fn redist() -> anyhow::Result<PathBuf> {
    let base = std::env::var_os("ProgramFiles(x86)").context("no Program Files (x86) folder")?;
    let vswhere = Path::new(&base).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let out = Command::new(&vswhere)
        .args(["-latest", "-products", "*", "-property", "installationPath"])
        .output()
        .with_context(|| format!("{} (install the MSVC Build Tools)", vswhere.display()))?;
    let studio = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let versions = Path::new(&studio).join("VC/Redist/MSVC");
    let mut found: Vec<(Vec<u32>, PathBuf)> = folders(&versions)?
        .into_iter()
        .filter_map(|d| Some((version(d.file_name()?.to_str()?)?, d)))
        .collect();
    found.sort();
    let (_, newest) = found
        .pop()
        .with_context(|| format!("no runtime in {}", versions.display()))?;
    folders(&newest.join("x64"))?
        .into_iter()
        .find(|d| d.extension().is_some_and(|e| e == "CRT"))
        .with_context(|| format!("no CRT folder in {}", newest.display()))
}

/// `14.44.35112` as numbers; other folders (`v143`) are not versions.
fn version(name: &str) -> Option<Vec<u32>> {
    name.split('.').map(|p| p.parse().ok()).collect()
}

fn folders(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let entries = fs::read_dir(dir).with_context(|| dir.display().to_string())?;
    Ok(entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.is_dir())
        .collect())
}

/// The runtime libraries a program or library names, in lower case.
fn named(bytes: &[u8]) -> BTreeSet<String> {
    let part = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.');
    bytes
        .split(|b| !part(b))
        .filter(|w| (12..40).contains(&w.len()))
        .map(|w| String::from_utf8_lossy(w).to_ascii_lowercase())
        .filter(|w| w.ends_with(DLL) && FAMILIES.iter().any(|f| w.starts_with(f)))
        .collect()
}

/// What is missing in an installed app: `<file> needs <library>`. A library has to be in the
/// folder of the file that needs it: Windows looks beside the running program, and llama-server
/// is not in the app's folder.
fn missing(app: &Path) -> anyhow::Result<(usize, Vec<String>)> {
    let (mut read, mut out, mut todo) = (0, vec![], vec![app.to_path_buf()]);
    while let Some(dir) = todo.pop() {
        todo.extend(folders(&dir)?);
        for e in fs::read_dir(&dir)? {
            let file = e?.path();
            let kind = file.extension().map(std::ffi::OsStr::to_ascii_lowercase);
            if !kind.is_some_and(|x| x == "exe" || x == "dll") {
                continue;
            }
            read += 1;
            for lib in named(&fs::read(&file)?) {
                if !dir.join(&lib).exists() {
                    let shown = file.strip_prefix(app).unwrap_or(&file);
                    out.push(format!("{} needs {lib}", shown.display()));
                }
            }
        }
    }
    out.sort();
    Ok((read, out))
}

/// The `package-check` command.
pub fn check(args: &[String]) -> anyhow::Result<()> {
    let [app] = args else {
        anyhow::bail!("usage: cargo xtask package-check <installed folder>");
    };
    let (read, missing) = missing(Path::new(app))?;
    anyhow::ensure!(read > 0, "{app}: no program or library there");
    for m in &missing {
        eprintln!("  - {m}");
    }
    anyhow::ensure!(
        missing.is_empty(),
        "package-check: {} missing",
        missing.len()
    );
    println!("package-check: ok ({read} programs and libraries)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_app_brings_the_runtime_it_names() -> anyhow::Result<()> {
        let app = std::env::temp_dir().join(format!("ep-package-{}", std::process::id()));
        let llama = app.join("llama");
        fs::create_dir_all(&llama)?;
        fs::write(app.join("onnx.dll"), b"\0MSVCP140.dll\0KERNEL32.dll\0")?;
        fs::write(llama.join("server.exe"), b"\0VCRUNTIME140_1.dll\0")?;
        assert_eq!(
            missing(&app)?.1,
            ["llama/server.exe", "onnx.dll"]
                .map(|f| f.replace('/', std::path::MAIN_SEPARATOR_STR))
                .into_iter()
                .zip(["vcruntime140_1.dll", "msvcp140.dll"])
                .map(|(f, l)| format!("{f} needs {l}"))
                .collect::<Vec<_>>()
        );
        fs::write(app.join("msvcp140.dll"), b"")?;
        // Beside the app is not beside llama-server.
        fs::write(app.join("vcruntime140_1.dll"), b"")?;
        assert_eq!(missing(&app)?.1.len(), 1);
        fs::write(llama.join("vcruntime140_1.dll"), b"")?;
        let (read, none) = missing(&app)?;
        fs::remove_dir_all(&app)?;
        assert_eq!((read, none), (5, vec![]));
        Ok(())
    }

    #[test]
    fn the_newest_runtime_is_chosen_by_number() {
        assert!(version("14.44.35112") > version("14.9.1"));
        assert_eq!(version("v143"), None);
    }
}
