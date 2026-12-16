//! `cargo xtask wiki-pack`: build a knowledge pack from Wikipedia pages (design
//! `docs/design/connections-2026-12-16.md` §9.6, §9.8).
//!
//! ```text
//! cargo xtask wiki-pack plan   [--scope <toml>] [--work <dir>]
//! cargo xtask wiki-pack select [--scope <toml>] [--work <dir>] [--limit <n>] [--pace-ms <ms>] [--network]
//! cargo xtask wiki-pack build  [--scope <toml>] [--work <dir>] [--limit <n>] --embedder <fake|model.gguf> [--server <exe>] [--out <dir>] [--from <folder>]
//! cargo xtask wiki-pack sample [--embedder <fake|model.gguf>] [--server <exe>] [--out <dir>]
//! cargo xtask wiki-pack check  <pack dir>
//! ```
//!
//! Only `select --network` downloads; everything else reads the cache or a folder.

mod api;
mod build;
mod embed;
mod select;
mod source;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};
use ep_connections_adapter_pack::Pack;
use serde::Deserialize;

/// A pack's scope file (`engines/connections/packs/core.toml`).
#[derive(Debug, Clone, Deserialize)]
pub struct Scope {
    pub id: String,
    pub name: String,
    pub version: String,
    /// What the pack covers, in words.
    #[serde(rename = "scope")]
    pub about: String,
    pub depth: u32,
    /// Trees too broad for `depth`: they go `broad_depth` deep (design §9.8).
    #[serde(default)]
    pub broad: Vec<String>,
    #[serde(default)]
    pub broad_depth: Option<u32>,
    pub target_pages: usize,
    pub min_formulas: usize,
    pub min_paragraph_chars: usize,
    pub class_words: Vec<String>,
    /// Words that name a method kind in a title or in what the first sentence says a page is.
    #[serde(default)]
    pub lead_words: Vec<String>,
    /// A first sentence that says one of these makes a page a field, never a method.
    #[serde(default)]
    pub field_phrases: Vec<String>,
    #[serde(default)]
    pub skip_title_prefixes: Vec<String>,
    pub categories: Vec<String>,
}

impl Scope {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        toml::from_str(&text).with_context(|| path.display().to_string())
    }
}

/// Pause between two requests unless `--pace-ms` says otherwise (§9.8).
const PACE: Duration = Duration::from_millis(1500);

struct Args {
    step: String,
    scope: PathBuf,
    work: PathBuf,
    out: Option<PathBuf>,
    from: Option<PathBuf>,
    embedder: Option<String>,
    server: PathBuf,
    limit: Option<usize>,
    pace: Duration,
    network: bool,
    rest: Vec<String>,
}

fn parse(root: &Path, args: &[String]) -> anyhow::Result<Args> {
    let server = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    let mut a = Args {
        step: args.first().cloned().unwrap_or_default(),
        scope: root.join("engines/connections/packs/core.toml"),
        work: root.join("target/wiki-pack"),
        out: None,
        from: None,
        embedder: None,
        server: root.join(".natives/llama-cpp-cpu").join(server),
        limit: None,
        pace: PACE,
        network: false,
        rest: Vec::new(),
    };
    let mut it = args.iter().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .with_context(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--scope" => a.scope = PathBuf::from(value()?),
            "--work" => a.work = PathBuf::from(value()?),
            "--out" => a.out = Some(PathBuf::from(value()?)),
            "--from" => a.from = Some(PathBuf::from(value()?)),
            "--embedder" => a.embedder = Some(value()?),
            "--server" => a.server = PathBuf::from(value()?),
            "--limit" => a.limit = Some(value()?.parse().context("--limit")?),
            "--pace-ms" => a.pace = Duration::from_millis(value()?.parse().context("--pace-ms")?),
            "--network" => a.network = true,
            other if other.starts_with("--") => bail!("unknown option {other}"),
            other => a.rest.push(other.to_owned()),
        }
    }
    Ok(a)
}

fn say(line: &str) {
    println!("{line}");
}

pub fn run(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let a = parse(root, args)?;
    match a.step.as_str() {
        "plan" => plan(&a),
        "select" => {
            let scope = Scope::load(&a.scope)?;
            let mut src = api_source(&a, a.network);
            let sel = select::select(&mut src, &scope, a.limit, &mut say)?;
            write_selection(&a.work, &scope, &sel)?;
            Ok(())
        }
        "build" => {
            let scope = Scope::load(&a.scope)?;
            let (sel, source) = match &a.from {
                Some(dir) => (
                    select::select(&mut source::Folder::open(dir)?, &scope, a.limit, &mut say)?,
                    format!("folder {}", dir.display()),
                ),
                // Never the network: build reads what select cached.
                None => (
                    select::select(&mut api_source(&a, false), &scope, a.limit, &mut say)?,
                    "en.wikipedia.org and www.wikidata.org (revisions as cached)".to_owned(),
                ),
            };
            let out = a
                .out
                .clone()
                .unwrap_or_else(|| root.join("target/packs").join(&scope.id));
            build_and_check(&a, &scope, &sel, &source, &out)
        }
        "sample" => {
            let dir = a
                .from
                .clone()
                .unwrap_or_else(|| root.join("fixtures/packs/sample"));
            let scope = Scope::load(&dir.join("scope.toml"))?;
            let sel = select::select(&mut source::Folder::open(&dir)?, &scope, a.limit, &mut say)?;
            for (t, why) in &sel.dropped {
                say(&format!("  left out {t}: {why}"));
            }
            let out = a
                .out
                .clone()
                .unwrap_or_else(|| root.join("target/packs/sample"));
            let mut a2 = a;
            a2.embedder.get_or_insert_with(|| "fake".into());
            build_and_check(&a2, &scope, &sel, "hand-written sample pages", &out)
        }
        "check" => {
            let dir = a.rest.first().context("check needs a pack folder")?;
            check(Path::new(dir))
        }
        _ => bail!(
            "usage: cargo xtask wiki-pack <plan|select|build|sample|check> (see xtask/src/wiki_pack/mod.rs)"
        ),
    }
}

fn api_source(a: &Args, network: bool) -> api::Api {
    api::Api::new(
        Box::new(api::Curl::new(&a.work)),
        &a.work.join("cache"),
        network,
        a.pace,
    )
}

fn plan(a: &Args) -> anyhow::Result<()> {
    let scope = Scope::load(&a.scope)?;
    let cached = api_source(a, false).cached();
    say(&format!(
        "pack {} ({}), version {}",
        scope.id, scope.name, scope.version
    ));
    say(&format!(
        "  {} category trees, depth {} ({} broad ones: depth {}):",
        scope.categories.len(),
        scope.depth,
        scope.broad.len(),
        scope.broad_depth.unwrap_or(scope.depth)
    ));
    for c in &scope.categories {
        say(&format!("    {c}"));
    }
    say(&format!(
        "  kept: a Wikidata class with one of [{}], or >= {} formulas and a title or first sentence naming one of [{}] (not a field: [{}])",
        scope.class_words.join(", "),
        scope.min_formulas,
        scope.lead_words.join(", "),
        scope.field_phrases.join(", ")
    ));
    say(&format!(
        "  target about {} pages; paragraphs of >= {} characters",
        scope.target_pages, scope.min_paragraph_chars
    ));
    say(&format!(
        "  estimate (design §9.6): 500-1,000 requests; at one every {:.1} s that is {}-{} minutes",
        a.pace.as_secs_f64(),
        500 * a.pace.as_millis() / 60_000,
        1000 * a.pace.as_millis() / 60_000
    ));
    say(&format!(
        "  {cached} answers already cached in {}",
        a.work.join("cache").display()
    ));
    say("  nothing is downloaded until: cargo xtask wiki-pack select --network");
    Ok(())
}

#[derive(serde::Serialize)]
struct SelectedLine<'a> {
    title: &'a str,
    page_id: u64,
    revision: u64,
    wikidata: Option<&'a str>,
    category: &'a str,
    reason: &'a str,
    paragraphs: usize,
    formulas: usize,
}

fn write_selection(work: &Path, scope: &Scope, sel: &select::Selection) -> anyhow::Result<()> {
    std::fs::create_dir_all(work)?;
    let mut text = String::new();
    for c in &sel.kept {
        text.push_str(&serde_json::to_string(&SelectedLine {
            title: &c.page.title,
            page_id: c.page.page_id,
            revision: c.page.revision,
            wikidata: c.page.wikidata.as_deref(),
            category: &c.category,
            reason: &c.reason,
            paragraphs: c.cut.paragraphs.len(),
            formulas: c.cut.formulas.len(),
        })?);
        text.push('\n');
    }
    std::fs::write(work.join("selected.jsonl"), text)?;
    let dropped = sel.dropped.iter().fold(String::new(), |mut s, (t, w)| {
        use std::fmt::Write as _;
        let _ = writeln!(s, "{t}\t{w}");
        s
    });
    std::fs::write(work.join("dropped.tsv"), dropped)?;
    let paragraphs: usize = sel.kept.iter().map(|c| c.cut.paragraphs.len()).sum();
    say(&format!(
        "selected {} of the target {} pages, {paragraphs} paragraphs; lists in {}",
        sel.kept.len(),
        scope.target_pages,
        work.display()
    ));
    Ok(())
}

fn build_and_check(
    a: &Args,
    scope: &Scope,
    sel: &select::Selection,
    source: &str,
    out: &Path,
) -> anyhow::Result<()> {
    let name = a
        .embedder
        .as_deref()
        .context("--embedder fake or --embedder <model.gguf> is needed")?;
    let mut embedder: Box<dyn embed::Embedder> = if name == "fake" {
        Box::new(embed::Fake)
    } else {
        Box::new(embed::LlamaServer::start(
            &a.server,
            Path::new(name),
            &a.work,
        )?)
    };
    let (m, r) = build::build(sel, scope, source, embedder.as_mut(), out, &mut say)?;
    drop(embedder);
    std::fs::create_dir_all(&a.work)?;
    std::fs::write(
        a.work.join(format!("{}-report.json", scope.id)),
        serde_json::to_string_pretty(&r)?,
    )?;
    let total: u64 = r.bytes.values().sum();
    say(&format!(
        "wrote {}: {} pages, {} paragraphs, {} formulas ({} signed), {} links; {} dims by {}; {:.1} MB; embedding {:.1} s ({} paragraphs cut to fit the model)",
        out.display(),
        m.pages,
        m.paragraphs,
        m.formulas,
        r.signed,
        m.links,
        m.dims,
        m.embedder,
        bytes_mb(total),
        r.embed_seconds,
        r.shortened
    ));
    check(out)
}

#[allow(clippy::cast_precision_loss)] // sizes shown to one decimal
fn bytes_mb(b: u64) -> f64 {
    b as f64 / 1_000_000.0
}

/// Open a pack (every hash checked) and ask each page's first paragraph for its nearest one.
pub fn check(dir: &Path) -> anyhow::Result<()> {
    let pack = Pack::open(dir)?;
    let mut own = 0;
    let mut asked = 0;
    for (page, _) in pack.pages.iter().enumerate() {
        let Some(i) = pack
            .paragraphs
            .iter()
            .position(|p| usize::try_from(p.page).ok() == Some(page))
        else {
            continue;
        };
        asked += 1;
        let v = pack.vector(i).context("a paragraph without a vector")?;
        // A paragraph with the same text elsewhere may come first: it is the same answer.
        let top = pack.nearest(&v, 1).first().map(|n| n.0);
        if top.is_some_and(|t| t == i || pack.paragraphs[t].text == pack.paragraphs[i].text) {
            own += 1;
        }
    }
    say(&format!(
        "check {}: hashes good, {} pages, {} paragraphs, {} formulas, {} links; {own} of {asked} pages find their own paragraph first",
        dir.display(),
        pack.pages.len(),
        pack.paragraphs.len(),
        pack.formulas.len(),
        pack.links.len()
    ));
    // For a look by eye: the nearest other page of the first pages.
    for (page, p) in pack.pages.iter().enumerate().take(12) {
        let Some(i) = pack
            .paragraphs
            .iter()
            .position(|q| usize::try_from(q.page).ok() == Some(page))
        else {
            continue;
        };
        let v = pack.vector(i).context("a paragraph without a vector")?;
        let other = pack
            .nearest(&v, 50)
            .into_iter()
            .find(|(j, _)| usize::try_from(pack.paragraphs[*j].page).ok() != Some(page));
        if let Some((j, score)) = other {
            let to = &pack.pages[usize::try_from(pack.paragraphs[j].page)?].title;
            say(&format!("  {} -> {to} ({score:.2})", p.title));
        }
    }
    anyhow::ensure!(
        own == asked,
        "{} pages did not find their own paragraph first",
        asked - own
    );
    Ok(())
}
