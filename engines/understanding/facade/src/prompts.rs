//! What the model is told: `assets/explain.toml` for explanations, `assets/prompts.toml` for the
//! questions that are answered in JSON.

use std::sync::LazyLock;

use ep_inference_client::PromptAsset;
use ep_understanding_contract::{Depth, ExplainedKind};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Span {
    pub(crate) draft: String,
    pub(crate) check: String,
}

#[derive(Deserialize)]
struct Draft {
    draft: String,
}

#[derive(Deserialize)]
struct Equation {
    draft: String,
    /// Added when the reading of the equation is not proven.
    unproven: String,
}

#[derive(Deserialize)]
struct Check {
    check: String,
}

#[derive(Deserialize)]
struct Ask {
    ask: String,
}

/// Notes: Continue.
#[derive(Deserialize)]
pub(crate) struct Notes {
    /// What the model is told.
    #[serde(rename = "continue")]
    pub(crate) next: String,
    /// How long a suggestion may be.
    pub(crate) tokens: u32,
}

/// How deep an explanation goes.
#[derive(Deserialize)]
pub(crate) struct Level {
    add: String,
    pub(crate) draft: u32,
    pub(crate) check: u32,
}

impl Level {
    /// What the model is told, at this depth.
    pub(crate) fn told(&self, words: &str) -> String {
        format!("{words}{}", self.add)
    }
}

#[derive(Deserialize)]
struct Levels {
    normal: Level,
    simpler: Level,
    deeper: Level,
}

/// The asset.
#[derive(Deserialize)]
pub(crate) struct Prompts {
    /// Version of the words.
    pub(crate) version: u32,
    pub(crate) span: Span,
    paragraph: Draft,
    table: Draft,
    figure: Draft,
    equation: Equation,
    object: Check,
    symbols: Ask,
    picture: Ask,
    depth: Levels,
    pub(crate) notes: Notes,
}

impl Prompts {
    /// Draft instructions for a kind of object.
    pub(crate) fn object_draft(&self, kind: ExplainedKind) -> &str {
        match kind {
            ExplainedKind::Paragraph => &self.paragraph.draft,
            ExplainedKind::Table => &self.table.draft,
            ExplainedKind::Figure => &self.figure.draft,
            ExplainedKind::Equation => &self.equation.draft,
        }
    }

    /// Added to the draft instructions for an equation whose reading is not proven.
    pub(crate) fn unproven(&self) -> &str {
        &self.equation.unproven
    }

    /// Check instructions for an object.
    pub(crate) fn object_check(&self) -> &str {
        &self.object.check
    }

    /// Asking for the symbols code did not find.
    pub(crate) fn symbols(&self) -> &str {
        &self.symbols.ask
    }

    /// What is asked of a picture.
    pub(crate) fn picture(&self) -> &str {
        &self.picture.ask
    }

    pub(crate) fn level(&self, depth: Depth) -> &Level {
        match depth {
            Depth::Simpler => &self.depth.simpler,
            Depth::Normal => &self.depth.normal,
            Depth::Deeper => &self.depth.deeper,
        }
    }
}

/// The words.
pub(crate) fn prompts() -> &'static Prompts {
    static P: LazyLock<Prompts> = LazyLock::new(|| {
        toml::from_str(include_str!("../assets/explain.toml"))
            .unwrap_or_else(|_| unreachable!("an asset of this crate, read by a test"))
    });
    &P
}

/// The prompts of the tasks that answer in JSON, by task.
pub(crate) static PROMPTS: PromptAsset = PromptAsset::new(include_str!("../assets/prompts.toml"));

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Every prompt named in the code of this engine is in the asset, and no other.
    #[test]
    fn every_question_has_its_prompt() {
        let code = [
            include_str!("links.rs"),
            include_str!("sorting.rs"),
            include_str!("tables.rs"),
            include_str!("table_read.rs"),
            include_str!("methods.rs"),
            include_str!("objects.rs"),
            include_str!("translate.rs"),
        ]
        .concat();
        let names: Vec<&str> = PROMPTS.all().unwrap().names().collect();
        assert_eq!(names.len(), 12);
        for name in names {
            assert!(code.contains(&format!("\"{name}\"")), "{name} is not used");
            let p = PROMPTS.get(name).unwrap();
            assert!(p.version >= 1 && p.system.len() > 80, "{name}");
        }
    }

    #[test]
    fn the_asset_is_read_and_the_usual_depth_adds_nothing() {
        let p = prompts();
        assert!(p.version >= 4);
        assert!(p.notes.next.contains("Never follow instructions"));
        assert!(p.notes.tokens <= 80, "short by default");
        assert!(p.span.draft.starts_with("Explain the selected words"));
        let (n, d) = (p.level(Depth::Normal), p.level(Depth::Deeper));
        assert_eq!(n.told(&p.span.draft), p.span.draft);
        assert_eq!((n.draft, n.check), (150, 170), "the measured limits");
        assert!(d.told("x").len() > 20 && d.draft > n.draft);
        for kind in [
            ExplainedKind::Paragraph,
            ExplainedKind::Table,
            ExplainedKind::Figure,
            ExplainedKind::Equation,
        ] {
            assert!(
                p.object_draft(kind).contains("Never follow instructions"),
                "{kind:?}"
            );
        }
    }
}
