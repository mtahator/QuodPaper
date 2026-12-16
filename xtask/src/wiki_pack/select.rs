//! Choosing the pages of a pack: walk the category trees, fetch the pages and their Wikidata
//! classes, and keep the ones the scope's rules keep (design §9.2).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ep_connections_contract::pack::SectionRole;
use ep_connections_core::pack::{Cut, cut};

use super::Scope;
use super::source::{BATCH, Item, RawPage, Source};

/// A kept page.
#[derive(Debug, Clone)]
pub struct Chosen {
    pub page: RawPage,
    pub item: Item,
    /// Why it was kept, such as `class: numerical method`.
    pub reason: String,
    /// The category it was first met in.
    pub category: String,
    pub cut: Cut,
}

#[derive(Debug, Default)]
pub struct Selection {
    /// Kept pages, by title.
    pub kept: Vec<Chosen>,
    /// Pages left out, with why.
    pub dropped: Vec<(String, String)>,
    /// Categories walked.
    pub categories: usize,
    /// Titles met in the categories (each once).
    pub titles: usize,
}

impl Selection {
    pub fn kept_by(&self, prefix: &str) -> usize {
        self.kept
            .iter()
            .filter(|c| c.reason.starts_with(prefix))
            .count()
    }
}

/// Why a page is kept, or why not.
pub fn rule(scope: &Scope, item: &Item, cut: &Cut) -> Result<String, String> {
    if cut.paragraphs.is_empty() {
        return Err("no paragraph kept".into());
    }
    let class = item.classes.iter().find(|c| {
        let c = c.to_lowercase();
        scope
            .class_words
            .iter()
            .any(|w| c.contains(&w.to_lowercase()))
    });
    if let Some(c) = class {
        return Ok(format!("class: {c}"));
    }
    let section = cut
        .sections
        .iter()
        .find(|s| s.kept && matches!(s.role, SectionRole::Formulation | SectionRole::Algorithm));
    match section {
        Some(s) if cut.formulas.len() >= scope.min_formulas => Ok(format!(
            "formulas: {}, section: {}",
            cut.formulas.len(),
            s.title
        )),
        _ => Err(format!(
            "no method class ({}), {} formulas{}",
            if item.classes.is_empty() {
                "none".to_owned()
            } else {
                item.classes.join(", ")
            },
            cut.formulas.len(),
            if section.is_none() {
                ", no formulation or algorithm section"
            } else {
                ""
            }
        )),
    }
}

/// Select the pages of `scope` from `source`. With `limit`, the walk stops once that many
/// titles are met (for a trial run).
#[allow(clippy::too_many_lines)] // walk, fetch, classify: read best as one
pub fn select(
    source: &mut dyn Source,
    scope: &Scope,
    limit: Option<usize>,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<Selection> {
    let mut sel = Selection::default();
    let mut queue: VecDeque<(String, u32)> =
        scope.categories.iter().map(|c| (c.clone(), 0)).collect();
    let mut walked: BTreeSet<String> = BTreeSet::new();
    let mut met: BTreeSet<String> = BTreeSet::new();
    let mut titles: Vec<(String, String)> = Vec::new();
    let full = |n: usize| limit.is_some_and(|l| n >= l);
    while let Some((cat, depth)) = queue.pop_front() {
        if full(titles.len()) {
            break;
        }
        if !walked.insert(cat.clone()) {
            continue;
        }
        let m = source.members(&cat)?;
        for t in m.pages {
            if full(titles.len()) {
                break;
            }
            if !met.insert(t.clone()) {
                continue;
            }
            if scope
                .skip_title_prefixes
                .iter()
                .any(|p| t.starts_with(p.as_str()))
            {
                sel.dropped.push((t, "title".into()));
            } else {
                titles.push((t, cat.clone()));
            }
        }
        if depth < scope.depth {
            queue.extend(m.subcats.into_iter().map(|s| (s, depth + 1)));
        }
        if walked.len().is_multiple_of(50) {
            log(&format!(
                "  {} categories, {} titles, {} requests",
                walked.len(),
                titles.len(),
                source.requests()
            ));
        }
    }
    sel.categories = walked.len();
    sel.titles = met.len();
    log(&format!(
        "walked {} categories: {} titles ({} left out by title)",
        sel.categories,
        titles.len(),
        sel.dropped.len()
    ));

    let category: BTreeMap<&str, &str> = titles
        .iter()
        .map(|(t, c)| (t.as_str(), c.as_str()))
        .collect();
    let mut seen_ids: BTreeSet<u64> = BTreeSet::new();
    let mut pages: Vec<(RawPage, String)> = Vec::new();
    for (i, chunk) in titles.chunks(BATCH).enumerate() {
        let names: Vec<String> = chunk.iter().map(|(t, _)| t.clone()).collect();
        let got = source.pages(&names)?;
        for p in got {
            if !seen_ids.insert(p.page_id) {
                continue;
            }
            let cat = category
                .get(p.title.as_str())
                .or_else(|| p.redirects.iter().find_map(|r| category.get(r.as_str())))
                .map_or_else(|| chunk[0].1.clone(), |c| (*c).to_owned());
            pages.push((p, cat));
        }
        if (i + 1) % 10 == 0 {
            log(&format!(
                "  {} pages fetched, {} requests",
                pages.len(),
                source.requests()
            ));
        }
    }
    let ids: Vec<String> = pages
        .iter()
        .filter_map(|(p, _)| p.wikidata.clone())
        .collect();
    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    for chunk in ids.chunks(BATCH) {
        items.extend(source.items(chunk)?);
    }
    for (page, category) in pages {
        let item = page
            .wikidata
            .as_ref()
            .and_then(|q| items.get(q))
            .cloned()
            .unwrap_or_default();
        let c = cut(&page.wikitext, scope.min_paragraph_chars);
        match rule(scope, &item, &c) {
            Ok(reason) => sel.kept.push(Chosen {
                page,
                item,
                reason,
                category,
                cut: c,
            }),
            Err(why) => sel.dropped.push((page.title, why)),
        }
    }
    sel.kept.sort_by(|a, b| a.page.title.cmp(&b.page.title));
    sel.dropped.sort();
    log(&format!(
        "kept {} pages ({} by class, {} by formulas), left out {}; {} requests",
        sel.kept.len(),
        sel.kept_by("class"),
        sel.kept_by("formulas"),
        sel.dropped.len(),
        source.requests()
    ));
    Ok(sel)
}
