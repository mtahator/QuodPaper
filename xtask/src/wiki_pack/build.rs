//! Building a pack from a selection: cut, sign, embed, link, write (design §9.6).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use ep_connections_adapter_pack::{PackContent, write};
use ep_connections_contract::pack::{
    PackFormula, PackLink, PackManifest, PackPage, PackParagraph, WIKIPEDIA_LICENCE,
};
use ep_connections_core::pack::title;
use ep_connections_core::signature;
use serde::Serialize;

use super::Scope;
use super::embed::{BATCH, Embedder};
use super::select::Selection;

/// What the build measured.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub pages: usize,
    pub paragraphs: usize,
    pub words: usize,
    pub formulas: usize,
    pub signed: usize,
    pub families: BTreeMap<String, usize>,
    pub links: usize,
    pub links_in_pack: usize,
    pub relations: usize,
    pub dims: usize,
    pub embed_seconds: f64,
    /// Paragraphs whose vector is of their beginning only (too long for the model).
    pub shortened: usize,
    pub bytes: BTreeMap<String, u64>,
}

/// The page's link on the English Wikipedia.
pub fn page_url(t: &str) -> String {
    let path: String = t
        .replace(' ', "_")
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~()',!:".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("https://en.wikipedia.org/wiki/{path}")
}

/// UTC time as RFC 3339, from the system clock.
pub fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // Days to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[allow(clippy::too_many_lines)] // the steps of §9.6 in order, read best as one
pub fn build(
    sel: &Selection,
    scope: &Scope,
    source: &str,
    embedder: &mut dyn Embedder,
    out: &Path,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<(PackManifest, Report)> {
    let mut r = Report::default();
    let mut index: BTreeMap<String, u32> = BTreeMap::new();
    for (i, c) in sel.kept.iter().enumerate() {
        let i = u32::try_from(i)?;
        index.insert(title(&c.page.title), i);
        for alt in &c.page.redirects {
            index.entry(title(alt)).or_insert(i);
        }
    }
    let mut content = PackContent::default();
    for (i, c) in sel.kept.iter().enumerate() {
        let page = u32::try_from(i)?;
        content.pages.push(PackPage {
            title: c.page.title.clone(),
            page_id: c.page.page_id,
            revision: c.page.revision,
            url: page_url(&c.page.title),
            wikidata: c.page.wikidata.clone(),
            sections: c.cut.sections.clone(),
            redirects: c.page.redirects.clone(),
            aliases: c.item.aliases.clone(),
            reason: c.reason.clone(),
        });
        for p in &c.cut.paragraphs {
            r.words += p.text.split_whitespace().count();
            content.paragraphs.push(PackParagraph {
                page,
                section: p.section,
                order: p.order,
                text: p.text.clone(),
            });
        }
        for f in &c.cut.formulas {
            let sig = signature::sign(&f.latex).ok();
            if let Some(s) = &sig {
                r.signed += 1;
                *r.families.entry(format!("{:?}", s.family)).or_default() += 1;
            }
            content.formulas.push(PackFormula {
                page,
                section: f.section,
                latex: f.latex.clone(),
                normal: sig.as_ref().map(|s| s.normal.clone()),
                hash: sig.as_ref().map(|s| s.hash.clone()),
                family: sig.as_ref().map(|s| format!("{:?}", s.family)),
            });
        }
        for l in &c.cut.links {
            let to_page = index.get(&title(&l.to)).copied().filter(|&t| t != page);
            if index.get(&title(&l.to)) == Some(&page) {
                continue; // a link to itself
            }
            r.links_in_pack += usize::from(to_page.is_some());
            r.relations += usize::from(l.relation.is_some());
            content.links.push(PackLink {
                from: page,
                to: l.to.clone(),
                to_page,
                relation: l.relation,
                sentence: l.sentence.clone(),
            });
        }
    }
    r.pages = content.pages.len();
    r.paragraphs = content.paragraphs.len();
    r.formulas = content.formulas.len();
    r.links = content.links.len();
    log(&format!(
        "cut {} pages: {} paragraphs ({} words), {} formulas ({} signed), {} links ({} relations)",
        r.pages, r.paragraphs, r.words, r.formulas, r.signed, r.links, r.relations
    ));

    let started = Instant::now();
    let texts: Vec<String> = content.paragraphs.iter().map(|p| p.text.clone()).collect();
    for (i, chunk) in texts.chunks(BATCH).enumerate() {
        let vs = embedder.embed(chunk)?;
        for v in vs {
            if r.dims == 0 {
                r.dims = v.len();
            }
            anyhow::ensure!(
                v.len() == r.dims,
                "vectors of {} and {} dimensions",
                r.dims,
                v.len()
            );
            content.vectors.extend(v);
        }
        if (i + 1) % 100 == 0 {
            log(&format!(
                "  embedded {} of {} paragraphs",
                (i + 1) * BATCH,
                texts.len()
            ));
        }
    }
    r.embed_seconds = started.elapsed().as_secs_f64();
    r.shortened = embedder.shortened();
    if r.dims == 0 {
        r.dims = 1; // an empty pack still has a vector length
    }
    let manifest = PackManifest {
        format: 0,
        id: scope.id.clone(),
        name: scope.name.clone(),
        version: scope.version.clone(),
        scope: scope.about.clone(),
        pages: 0,
        paragraphs: 0,
        formulas: 0,
        links: 0,
        built_at: now_utc(),
        source: source.to_owned(),
        embedder: embedder.id(),
        dims: u32::try_from(r.dims)?,
        signature_table: signature::TABLE_VERSION,
        licence: WIKIPEDIA_LICENCE.into(),
        attribution: "Text from the English Wikipedia pages named in pages.jsonl, by their authors, under CC BY-SA 4.0."
            .into(),
        files: BTreeMap::new(),
    };
    let m = write(out, manifest, &content)?;
    for entry in std::fs::read_dir(out)?.flatten() {
        let len = entry.metadata().map_or(0, |m| m.len());
        r.bytes
            .insert(entry.file_name().to_string_lossy().into_owned(), len);
    }
    Ok((m, r))
}
