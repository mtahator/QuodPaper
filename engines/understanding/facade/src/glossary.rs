//! `understanding.glossary` (P1.M7.UND.2): the abbreviations and terms a paper defines, and its
//! symbols, each where it is defined. Code only.

use ep_bus::{CommandError, Cx};
use ep_document_contract::DocInfo;
use ep_understanding_contract::{
    Glossary, GlossaryEntry, GlossaryKind, GlossaryRequest, MathWords, commands as cmd,
};
use ep_understanding_core::glossary::{self, Kind};
use serde_json::json;

use super::Understanding;
use super::equations::Pages;

/// Pages read.
const PAGES: u32 = 60;

impl Understanding {
    /// The glossary of a paper.
    ///
    /// # Errors
    /// The file cannot be read.
    pub async fn glossary(&self, cx: &Cx, i: GlossaryRequest) -> Result<Glossary, CommandError> {
        let info: DocInfo = self
            .link()
            .call(cx, "document.info", json!({ "file": i.file }))
            .await?;
        let mut pages = Vec::new();
        for page in 1..=info.pages.min(PAGES) {
            let t = self.page(cx, &i.file, page).await;
            if !t.text.is_empty() {
                pages.push(t);
            }
        }
        let pages = Pages::new(pages);
        let found = glossary::abbreviations_in(&pages.text)
            .into_iter()
            .chain(glossary::terms_in(&pages.text));
        let mut entries: Vec<GlossaryEntry> = found
            .filter_map(|e| {
                let (page, y) = pages.place_byte(e.at)?;
                Some(GlossaryEntry {
                    term: e.term,
                    meaning: e.meaning,
                    kind: match e.kind {
                        Kind::Abbreviation => GlossaryKind::Abbreviation,
                        Kind::Term => GlossaryKind::Term,
                    },
                    page,
                    y,
                    latex: None,
                })
            })
            .collect();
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
