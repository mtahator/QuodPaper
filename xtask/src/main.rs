//! Repository automation for `QuodPaper`.
//!
//! ```text
//! cargo xtask check [--fast|--full]  every check of a change (checks.rs)
//! cargo xtask arch-check      dependency rules + OS isolation (technical-structure.md §3.3)
//! cargo xtask set-name "<N>" rename the product everywhere (source: product.toml)
//! cargo xtask gen             JSON Schemas (spec/schemas) and TypeScript bindings (ui/bindings)
//! cargo xtask schema-check    committed schemas and bindings match the generated ones
//! cargo xtask fetch-natives [name...]  download pinned native libraries and verify their hashes
//!                             (vc-runtime: the Visual C++ runtime, copied from Visual Studio)
//! cargo xtask package-check <folder>  an installed Windows app brings the runtime it needs
//! cargo xtask tools           the archive with `ep` and `ep-mcp` for a release (target/tools)
//! cargo xtask fetch-fixtures [part of a name...]  download pinned fixture papers and verify their hashes
//! cargo xtask fetch-models [--all]  download the pinned page models (bundled ones; --all: every one)
//! cargo xtask eval [<set>…] [--save-baseline] [--allow-missing]  measure quality against fixtures/golden
//! cargo xtask intel-score [--review] [--paper <part of name>]  `eval intel`, missing papers allowed
//! cargo xtask connections-score [--methods <json>] [--pairs <json>]  `eval connections`, missing results allowed
//! cargo xtask wiki-pack <plan|select|build|sample|check>  build a knowledge pack from Wikipedia pages (only `select --network` downloads)
//! ```

mod arch;
mod checks;
mod download;
mod eval;
mod fixtures;
mod layout;
mod models;
mod natives;
mod os_scan;
mod practices;
mod product;
mod release;
mod schema;
mod shared;
mod tools;
mod topics;
mod ts;
mod vc_runtime;
mod wiki_pack;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = repo_root();
    let result = match args.first().map(String::as_str) {
        Some("arch-check") => arch_check(&root),
        Some("set-name") => match args.get(1) {
            Some(n) => product::set_name(&root, n),
            None => Err(anyhow::anyhow!("usage: cargo xtask set-name \"<Name>\"")),
        },
        Some("check") => checks::run(&root, &args[1..]),
        Some("practices") => practices::run(&root, &args[1..]),
        Some("release") => release::run(&root, &args[1..]),
        Some("topics") => topics::run(&root, &args[1..]),
        Some("gen") => schema::generate(&root),
        Some("schema-check") => schema::check(&root),
        Some("fetch-natives") => natives::fetch(&root, &args[1..]),
        Some("tools") => tools::run(&root),
        Some("package-check") => vc_runtime::check(&args[1..]),
        Some("fetch-fixtures") => fixtures::fetch(&root, &args[1..]),
        Some("fetch-models") => models::fetch(&root, &args[1..]),
        Some("eval") => eval::run(&root, &args[1..]),
        Some("intel-score") => eval::intel::run(&root, &args[1..]),
        Some("wiki-pack") => wiki_pack::run(&root, &args[1..]),
        Some("connections-score") => eval::connections::run(&root, &args[1..]),
        _ => {
            eprintln!(
                "usage: cargo xtask <check | arch-check | topics | practices | release | gen | schema-check | set-name | fetch-natives | package-check | tools | fetch-fixtures | fetch-models | eval | intel-score | connections-score>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn arch_check(root: &Path) -> anyhow::Result<()> {
    let metadata = cargo_metadata::MetadataCommand::new()
        .manifest_path(root.join("Cargo.toml"))
        .no_deps()
        .exec()?;
    let mut violations = arch::check(&metadata, root);
    violations.extend(shared::check(root));
    violations.extend(os_scan::scan(root)?);
    violations.extend(product::check(root)?);
    if violations.is_empty() {
        println!("arch-check: ok ({} crates)", metadata.packages.len());
        return Ok(());
    }
    for v in &violations {
        eprintln!("  - {v}");
    }
    anyhow::bail!("arch-check: {} violation(s)", violations.len())
}

/// The workspace root: the parent of this crate's directory.
fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map_or(manifest_dir.clone(), Path::to_path_buf)
}
