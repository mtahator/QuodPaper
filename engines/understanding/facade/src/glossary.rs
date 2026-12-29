//! `understanding.glossary` (P1.M7.UND.2): the abbreviations and terms a paper defines, and its
//! symbols, each where it is defined. Code only.

use ep_bus::{CommandError, Cx};
use ep_document_contract::PaperPage;
use ep_knowledge_contract::{Meaning, MeaningFrom};
use ep_text::abbreviations::key;
use ep_understanding_contract::{
    Glossary, GlossaryEntry, GlossaryFrom, GlossaryKind, GlossaryRequest, MathWords,
    commands as cmd,
};
use ep_understanding_core::glossary::{self, Kind};
use serde_json::json;

use super::Understanding;
use super::equations::Pages;

/// Pages read.
const PAGES: usize = 60;

impl Understanding {
    /// The glossary of a paper.
    ///
    /// # Errors
    /// The file cannot be read.
    pub async fn glossary(&self, cx: &Cx, i: GlossaryRequest) -> Result<Glossary, CommandError> {
        let pages = self.paper(cx, &i.file, PAGES, false).await?;
        let pages = Pages::new(pages.into_iter().map(PaperPage::body).collect());
        let found = glossary::abbreviations_in(&pages.text)
            .into_iter()
            .chain(glossary::terms_in(&pages.text));
        let mut entries: Vec<GlossaryEntry> = found
            .filter_map(|e| {
                let (page, y) = pages.place_byte(e.at)?;
                Some(GlossaryEntry {
                    term: e.term.replace('\u{ad}', ""),
                    meaning: e.meaning.replace('\u{ad}', ""),
                    kind: match e.kind {
                        Kind::Abbreviation => GlossaryKind::Abbreviation,
                        Kind::Term => GlossaryKind::Term,
                    },
                    page,
                    y,
                    latex: None,
                    from: GlossaryFrom::Paper,
                })
            })
            .collect();
        add_meanings(&mut entries, self.meanings(cx, &i.file).await, &pages);
        // The paper's symbols, when its formulas can be read.
        if let Ok(words) = self
            .link()
            .call::<MathWords>(cx, cmd::MATH_WORDS, json!({ "file": i.file }))
            .await
        {
            for s in words.paper {
                if !s.meaning.trim().is_empty() && !entries.iter().any(|e| e.term == s.printed) {
                    entries.push(GlossaryEntry {
                        term: s.printed,
                        meaning: s.meaning,
                        kind: GlossaryKind::Symbol,
                        page: s.page,
                        y: 0.0,
                        latex: Some(s.latex),
                        from: GlossaryFrom::Paper,
                    });
                }
            }
        }
        entries.sort_by(|a, b| {
            a.term
                .to_lowercase()
                .cmp(&b.term.to_lowercase())
                .then(a.page.cmp(&b.page))
        });
        Ok(Glossary { entries })
    }
}

/// Where an abbreviation first stands in the paper.
fn first(short: &str, pages: &Pages) -> Option<(u32, f32)> {
    let short = key(short);
    let mut at = 0;
    for word in pages.text.split(|c: char| !c.is_alphanumeric()) {
        if key(word) == short || word.strip_suffix('s').is_some_and(|w| key(w) == short) {
            return pages.place_byte(at);
        }
        at += word.len();
        at += pages.text[at..].chars().next().map_or(0, char::len_utf8);
    }
    None
}

/// Put what Knowledge knows of the abbreviations into the glossary: what a person said in the
/// place of what the paper defines, and those the paper uses without a definition.
fn add_meanings(entries: &mut Vec<GlossaryEntry>, known: Vec<Meaning>, pages: &Pages) {
    let defined: Vec<String> = entries
        .iter()
        .filter(|e| e.kind == GlossaryKind::Abbreviation)
        .map(|e| key(&e.term))
        .collect();
    for m in known {
        let same = |e: &GlossaryEntry| {
            e.kind == GlossaryKind::Abbreviation && key(&e.term) == key(&m.short)
        };
        let own = entries.iter().find(|e| same(e)).cloned();
        let from = match m.from {
            MeaningFrom::Person => GlossaryFrom::Person,
            MeaningFrom::Paper => GlossaryFrom::Paper,
            MeaningFrom::Cues => GlossaryFrom::Cues,
        };
        if from != GlossaryFrom::Person && defined.contains(&key(&m.short)) {
            // The same definition, read from the passages: there the words broken at the end of a
            // line are whole.
            if from == GlossaryFrom::Paper {
                for e in entries.iter_mut().filter(|e| same(e)) {
                    e.meaning.clone_from(&m.long);
                }
            }
            continue;
        }
        let (term, page, y) = match own {
            Some(e) => (e.term, e.page, e.y),
            None => match first(&m.short, pages) {
                Some((page, y)) => (m.short.clone(), page, y),
                None => (m.short.clone(), m.page.unwrap_or(1), 0.0),
            },
        };
        if from == GlossaryFrom::Person {
            entries.retain(|e| !same(e));
        }
        entries.push(GlossaryEntry {
            term,
            meaning: m.long,
            kind: GlossaryKind::Abbreviation,
            page,
            y,
            latex: None,
            from,
        });
    }
}
