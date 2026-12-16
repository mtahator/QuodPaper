//! Choosing the pages of a pack: walk the category trees, fetch the pages and their Wikidata
//! classes, and keep the ones the scope's rules keep (design §9.2).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ep_connections_core::pack::{Cut, cut};

use super::Scope;
use super::source::{BATCH, Head, Item, RawPage, Source};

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
    /// Titles met in each tree (by its top category).
    pub trees: BTreeMap<String, usize>,
    /// Titles that passed stage A and had their text fetched.
    pub candidates: usize,
}

impl Selection {
    pub fn kept_by(&self, prefix: &str) -> usize {
        self.kept
            .iter()
            .filter(|c| c.reason.starts_with(prefix))
            .count()
    }
}

/// Whether `text` holds one of `words` as a word (plurals too: method, methods, equations).
fn names_one(text: &str, words: &[String]) -> Option<String> {
    let t = text.to_lowercase();
    let tokens: Vec<&str> = t
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().find_map(|w| {
        let w = w.to_lowercase();
        let parts: Vec<&str> = w.split(' ').collect();
        let hit = tokens.windows(parts.len()).any(|win| {
            win.iter().zip(&parts).enumerate().all(|(k, (a, b))| {
                let last = k + 1 == parts.len();
                *a == *b
                    || (last && (a.strip_suffix('s') == Some(b) || a.strip_suffix("es") == Some(b)))
            })
        });
        hit.then_some(w)
    })
}

/// What the first sentence says the page is: the words after its first " is ", " are " or
/// " refers to " (so "In numerical analysis, X is a polynomial" gives "a polynomial").
pub fn defined_as(sentence: &str) -> &str {
    [" is ", " are ", " refers to ", " was "]
        .iter()
        .filter_map(|v| sentence.find(v).map(|i| i + v.len()))
        .min()
        .map_or(sentence, |i| &sentence[i..])
}

/// Why a page is kept, or why not (design §9.2, tuned on the first trial, §9.8):
/// 1. a Wikidata class names a method kind; or
/// 2. enough formulas, and the title or what the first sentence says the page is names a
///    method kind, unless that sentence makes it a field ("is the study of").
pub fn rule(scope: &Scope, title: &str, item: &Item, cut: &Cut) -> Result<String, String> {
    if cut.paragraphs.is_empty() {
        return Err("no paragraph kept".into());
    }
    let class = item
        .classes
        .iter()
        .find(|c| names_one(c, &scope.class_words).is_some());
    if let Some(c) = class {
        return Ok(format!("class: {c}"));
    }
    let sentence = cut.first_sentence.as_deref().unwrap_or("");
    let definition = defined_as(sentence);
    let lower = definition.to_lowercase();
    let field = scope
        .field_phrases
        .iter()
        .find(|p| lower.starts_with(&p.to_lowercase()));
    let named = names_one(title, &scope.lead_words)
        .map(|w| format!("title: {w}"))
        .or_else(|| names_one(definition, &scope.lead_words).map(|w| format!("defined as: {w}")));
    let classes = if item.classes.is_empty() {
        "none".to_owned()
    } else {
        item.classes.join(", ")
    };
    let n = cut.formulas.len();
    match (named, field) {
        (_, Some(p)) => Err(format!("a field ({p}), class {classes}, {n} formulas")),
        (Some(why), None) if n >= scope.min_formulas => Ok(format!("formulas: {n}, {why}")),
        (Some(_), None) => Err(format!("no method class ({classes}), {n} formulas")),
        (None, None) => Err(format!(
            "no method class ({classes}), {n} formulas, names no method kind"
        )),
    }
}

/// Stage A (design §9.8): whether a title is worth its full text, from its Wikidata classes, its
/// title and its short description. `Err` says why not.
pub fn candidate(scope: &Scope, head: &Head, item: &Item) -> Result<(), String> {
    if item
        .classes
        .iter()
        .any(|c| names_one(c, &scope.class_words).is_some())
    {
        return Ok(());
    }
    let desc = head.description.as_deref().unwrap_or("");
    let lower = desc.to_lowercase();
    if let Some(p) = scope.field_phrases.iter().find(|p| {
        let p = p.to_lowercase();
        lower.starts_with(&p)
            || lower.starts_with(p.trim_start_matches("a ").trim_start_matches("the "))
    }) {
        return Err(format!("stage A: a field ({p})"));
    }
    if names_one(&head.title, &scope.lead_words).is_some()
        || names_one(desc, &scope.lead_words).is_some()
    {
        return Ok(());
    }
    let classes = if item.classes.is_empty() {
        "none".to_owned()
    } else {
        item.classes.join(", ")
    };
    Err(format!(
        "stage A: no method class ({classes}), title and description name no method kind"
    ))
}

/// The tree a category was reached from, and how deep that tree goes.
fn depth_of(scope: &Scope, root: &str) -> u32 {
    if scope.broad.iter().any(|b| b == root) {
        scope.broad_depth.unwrap_or(scope.depth)
    } else {
        scope.depth
    }
}

/// Select the pages of `scope` from `source`, in two stages (design §9.8). With `limit`, the
/// walk stops once that many titles are met (for a trial run).
#[allow(clippy::too_many_lines)] // walk, stage A, stage B: read best as one
pub fn select(
    source: &mut dyn Source,
    scope: &Scope,
    limit: Option<usize>,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<Selection> {
    let mut sel = Selection::default();
    // (category, depth, tree)
    let mut queue: VecDeque<(String, u32, String)> = scope
        .categories
        .iter()
        .map(|c| (c.clone(), 0, c.clone()))
        .collect();
    let mut walked: BTreeSet<String> = BTreeSet::new();
    let mut met: BTreeSet<String> = BTreeSet::new();
    let mut titles: Vec<(String, String)> = Vec::new();
    let full = |n: usize| limit.is_some_and(|l| n >= l);
    while let Some((cat, depth, tree)) = queue.pop_front() {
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
            *sel.trees.entry(tree.clone()).or_default() += 1;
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
        if depth < depth_of(scope, &tree) {
            queue.extend(m.subcats.into_iter().map(|s| (s, depth + 1, tree.clone())));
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
    for (tree, n) in &sel.trees {
        log(&format!("  {n:>6} titles from {tree}"));
    }

    // Stage A: ids, items and short descriptions of every title; no text.
    let category: BTreeMap<&str, &str> = titles
        .iter()
        .map(|(t, c)| (t.as_str(), c.as_str()))
        .collect();
    let mut seen_ids: BTreeSet<u64> = BTreeSet::new();
    let mut heads: Vec<(Head, String)> = Vec::new();
    for (i, chunk) in titles.chunks(BATCH).enumerate() {
        let names: Vec<String> = chunk.iter().map(|(t, _)| t.clone()).collect();
        for h in source.heads(&names)? {
            if !seen_ids.insert(h.page_id) {
                continue;
            }
            let cat = category
                .get(h.title.as_str())
                .or_else(|| h.redirects.iter().find_map(|r| category.get(r.as_str())))
                .map_or_else(|| chunk[0].1.clone(), |c| (*c).to_owned());
            heads.push((h, cat));
        }
        if (i + 1) % 50 == 0 {
            log(&format!(
                "  stage A: {} titles read, {} requests",
                heads.len(),
                source.requests()
            ));
        }
    }
    let ids: Vec<String> = heads
        .iter()
        .filter_map(|(h, _)| h.wikidata.clone())
        .collect();
    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    for (i, chunk) in ids.chunks(BATCH).enumerate() {
        items.extend(source.items(chunk)?);
        if (i + 1) % 50 == 0 {
            log(&format!(
                "  stage A: {} items read, {} requests",
                items.len(),
                source.requests()
            ));
        }
    }
    let item_of = |h: &Head| {
        h.wikidata
            .as_ref()
            .and_then(|q| items.get(q))
            .cloned()
            .unwrap_or_default()
    };
    let mut candidates: Vec<(Head, String)> = Vec::new();
    for (h, cat) in heads {
        match candidate(scope, &h, &item_of(&h)) {
            Ok(()) => candidates.push((h, cat)),
            Err(why) => sel.dropped.push((h.title, why)),
        }
    }
    sel.candidates = candidates.len();
    log(&format!(
        "stage A: {} candidates of {} pages; {} requests",
        candidates.len(),
        sel.candidates
            + sel
                .dropped
                .iter()
                .filter(|d| d.1.starts_with("stage A"))
                .count(),
        source.requests()
    ));

    // Stage B: the full text of the candidates only, and the rules.
    let category_of: BTreeMap<String, String> = candidates
        .iter()
        .map(|(h, c)| (h.title.clone(), c.clone()))
        .collect();
    let names: Vec<String> = candidates.iter().map(|(h, _)| h.title.clone()).collect();
    let mut pages: Vec<RawPage> = Vec::new();
    for (i, chunk) in names.chunks(BATCH).enumerate() {
        pages.extend(source.pages(chunk)?);
        if (i + 1) % 10 == 0 {
            log(&format!(
                "  stage B: {} pages fetched, {} requests",
                pages.len(),
                source.requests()
            ));
        }
    }
    let mut kept_ids: BTreeSet<u64> = BTreeSet::new();
    for page in pages {
        if !kept_ids.insert(page.page_id) {
            continue;
        }
        let item = page
            .wikidata
            .as_ref()
            .and_then(|q| items.get(q))
            .cloned()
            .unwrap_or_default();
        let c = cut(&page.wikitext, scope.min_paragraph_chars);
        let category = category_of.get(&page.title).cloned().unwrap_or_default();
        match rule(scope, &page.title, &item, &c) {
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
