#![allow(clippy::unwrap_used)]

use ep_connections_contract::profile::{PaperText, ParagraphRole, TextParagraph};

use super::*;
use crate::profile::{self, KnownNames, paper};

fn para(n: u32, role: ParagraphRole, text: &str) -> TextParagraph {
    TextParagraph {
        n,
        role,
        section: String::new(),
        pages: [n + 1, n + 1],
        text: text.into(),
    }
}

fn profiled() -> Profile {
    let t = PaperText {
        paper: paper(7),
        title: Some("Reduced models of a wake".into()),
        doi: None,
        paragraphs: vec![
            para(
                0,
                ParagraphRole::Abstract,
                "We build reduced models of the wake behind a cylinder from snapshots of the flow.",
            ),
            para(
                1,
                ParagraphRole::Introduction,
                "Many authors used the finite element method for such flows.",
            ),
            para(
                2,
                ParagraphRole::Method,
                "The snapshots are decomposed by proper orthogonal decomposition into a few modes. A Galerkin projection of the equations onto these modes gives the model.",
            ),
        ],
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    };
    profile::profile(&t, &KnownNames::default(), 0)
}

fn said(name: &str, quote: &str) -> Said {
    Said {
        name: name.into(),
        quote: quote.into(),
    }
}

#[test]
fn the_prompt_gives_the_abstract_then_the_method_part() {
    let p = profiled();
    let (user, data) = prompt(&p);
    assert!(user.contains("Reduced models of a wake"));
    let (a, m) = (
        data.find("We build").unwrap(),
        data.find("The snapshots").unwrap(),
    );
    assert!(a < m);
    assert!(!data.contains("Many authors"));
    assert!(worth_asking(&p));
}

#[test]
fn a_method_is_taken_only_with_its_name_in_a_quote_of_the_paper() {
    let mut p = profiled();
    let answer = vec![
        // Kept: the name is in the quote and the quote in the paper.
        said(
            "proper orthogonal decomposition",
            "The snapshots are decomposed by proper orthogonal decomposition into a few modes.",
        ),
        said(
            "Galerkin projection",
            "A Galerkin projection of the equations onto these modes gives the model.",
        ),
        // The quote is not the paper's.
        said(
            "dynamic mode decomposition",
            "We apply dynamic mode decomposition to the snapshots.",
        ),
        // The name is not in the quote.
        said(
            "reduced basis method",
            "The snapshots are decomposed by proper orthogonal decomposition into a few modes.",
        ),
        // No name.
        said(
            "it",
            "A Galerkin projection of the equations onto these modes gives the model.",
        ),
    ];
    assert_eq!(merge(&mut p, &answer), 2);
    let pod = p
        .mentions
        .iter()
        .find(|m| m.key == "proper orthogonal decomposition")
        .unwrap();
    assert_eq!(pod.role, ParagraphRole::Abstract);
    assert_eq!(pod.paragraph, 2);
    assert_eq!(pod.page, 3);
    assert_eq!(
        p.mentions
            .iter()
            .filter(|m| m.key == "proper orthogonal decomposition")
            .count(),
        1
    );
    assert!(
        !p.mentions
            .iter()
            .any(|m| m.key == "dynamic mode decomposition")
    );
    assert!(!p.mentions.iter().any(|m| m.key == "reduced basis method"));
}

#[test]
fn a_name_in_the_plural_inside_a_quote_is_still_its_name() {
    let mut p = profiled();
    p.paragraphs[2].text =
        "Proper orthogonal decompositions of the snapshots give a few modes of the wake.".into();
    let quote = p.paragraphs[2].text.clone();
    let answer = vec![said("proper orthogonal decomposition", &quote)];
    assert_eq!(merge(&mut p, &answer), 1);
    // Another method that ends in the same word is not named by it.
    assert_eq!(
        merge(&mut p, &[said("singular value decomposition", &quote)]),
        0
    );
}

#[test]
fn what_any_study_does_is_no_method_of_its_own() {
    let mut p = profiled();
    let before = p.mentions.len();
    p.paragraphs[0].text = "We wrote a narrative review with a wide search strategy.".into();
    let quote = p.paragraphs[0].text.clone();
    let said = [
        said("narrative review", &quote),
        said("search strategy", &quote),
    ];
    assert_eq!(merge(&mut p, &said), 0);
    assert_eq!(p.mentions.len(), before);
}
