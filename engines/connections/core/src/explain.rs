//! Checking an edge and explaining it (design §10.4, §16.8, E9): the prompt from the edge's
//! evidence, and the check of the answer. The model call is the facade's.

use ep_connections_contract::{Channel, Edge, EdgeKind, Evidence, ExplanationDropped, Side};
use std::fmt::Write as _;

use crate::card::found;

/// The JSON Schema of the answer. Its fields are filled in the order of their names (the
/// schema is read into a sorted map): first the sentence, then the quotes it rests on, then
/// whether they have anything to do with each other and whether they show the connection that was
/// suggested, so the model judges after it has written (design §20.7).
pub const SCHEMA: &str = r#"{"type":"object","properties":{"explanation":{"type":"string"},"quotes":{"type":"array","items":{"type":"integer"}},"related":{"type":"boolean"},"shown":{"type":"boolean"}},"required":["explanation","quotes","related","shown"]}"#;

/// The JSON Schema of the answer when a reason is asked about once more: what the quotes say,
/// then the verdict.
pub const CHECK_SCHEMA: &str = r#"{"type":"object","properties":{"reason":{"type":"string"},"shown":{"type":"boolean"}},"required":["reason","shown"]}"#;

/// The second question about the reason of a link, in other words and with only its two quotes.
#[must_use]
pub fn check_prompt(kind: EdgeKind, name: &str, quotes: &[String; 2]) -> (String, String) {
    let user = if name.is_empty() {
        "Are these two passages about the same subject? Answer JSON only.".to_owned()
    } else {
        format!(
            "Does each of the two passages, read alone, speak of \"{name}\" (or a close form of it) \
             in the same meaning, so that one may say: {}? Answer JSON only.",
            kind_words(kind)
        )
    };
    let data = format!(
        "[first paper] {}\n[second paper] {}\n",
        quotes[0], quotes[1]
    );
    (user, data)
}

/// Whether a sentence that should say how two papers connect says that they do not.
#[must_use]
pub fn denies(sentence: &str) -> bool {
    const NO: &[&str] = &[
        "not related",
        "unrelated",
        "no connection",
        "no direct connection",
        "no clear connection",
        "not connected",
        "do not connect",
        "does not connect",
        "do not share",
        "does not share",
        "nothing in common",
        "are not the same",
        "is not the same",
        "different things",
        "do not show",
        "does not show",
        "do not support",
        "does not support",
        "no evidence",
    ];
    let s = ep_text::squash(&sentence.replace('\u{2019}', "'")).to_lowercase();
    let s = s.replace("don't", "do not").replace("doesn't", "does not");
    NO.iter().any(|n| s.contains(n))
}

/// The type of an edge in words.
#[must_use]
pub fn kind_words(k: EdgeKind) -> &'static str {
    match k {
        EdgeKind::SameEquation => "they solve the same equation (also after a named special case)",
        EdgeKind::SameMethodOtherNames => "they use the same method under different names",
        EdgeKind::SameMethod => "they use the same method",
        EdgeKind::SpecialCase => "one method is a special case of the other",
        EdgeKind::MethodAppliedToProblem => "one paper's method is applied to the other's problem",
        EdgeKind::SameProblem => "they study the same problem",
        EdgeKind::CrossFieldAnalogy => "their methods are analogous across fields",
        EdgeKind::SharedData => "they share data or tools",
        EdgeKind::SharedSource => "they rest on the same sources",
        EdgeKind::Related => "they are related in meaning",
    }
}

fn side(e: &Evidence) -> &'static str {
    match e.side {
        Side::A => "paper A",
        Side::B => "paper B",
        Side::Node => "reference text",
    }
}

/// What the link stands on (design §19.1), one line each, for the prompt (design §20.7).
fn stands_on(edge: &Edge) -> String {
    let mut out = String::new();
    for x in edge.shared.iter().take(5) {
        let what = match x.channel {
            Channel::Equation => "equation",
            Channel::Method => "method",
            Channel::Sources => "sources",
            Channel::Words => "terms",
            _ => continue,
        };
        let mut line = if x.name.is_empty() {
            what.to_owned()
        } else {
            format!("{what}: {}", x.name)
        };
        if let Some(a) = &x.a {
            let _ = write!(line, "; paper A calls it {a}");
        }
        if let Some(b) = &x.b {
            let _ = write!(line, "; paper B calls it {b}");
        }
        if x.cites {
            line.push_str("; one paper cites the other");
        }
        if x.count > 0 {
            let _ = write!(line, "; {} references in common", x.count);
        }
        let _ = writeln!(out, "- {line}");
    }
    out
}

/// The user message and the data part: the suggested type, what the link was found to stand
/// on, and the numbered quotes.
#[must_use]
pub fn prompt(edge: &Edge) -> (String, String) {
    let on = stands_on(edge);
    let user = if on.is_empty() {
        format!(
            "Suggested connection: {}. Check it against the quotes given as data. Answer JSON only.",
            kind_words(edge.kind)
        )
    } else {
        format!(
            "Suggested connection: {}. It was found to stand on:\n{on}Check it against the quotes \
             given as data. Answer JSON only.",
            kind_words(edge.kind)
        )
    };
    let mut data = String::new();
    for (i, e) in edge.evidence.iter().enumerate() {
        let _ = writeln!(data, "[{}] ({}) {}", i + 1, side(e), e.quote);
    }
    (user, data)
}

/// The sentence to show, after the check (design §10.4, item 2): the model says the quotes show
/// it, the sentence is short, the quotes it rests on exist, and every text it puts in quotation
/// marks is in one of the quotes. Otherwise why it was dropped (design §20.7); the edge then shows
/// its evidence without a sentence.
///
/// # Errors
/// The reason the sentence is not kept.
pub fn checked(
    edge: &Edge,
    related: bool,
    sentence: &str,
    quotes: &[i64],
) -> Result<String, ExplanationDropped> {
    // One line, plain quotes: the sentence is shown, and its quoted words are looked for.
    let s = ep_text::squash(
        &sentence
            .replace('\u{ad}', "")
            .replace(['\u{2018}', '\u{2019}'], "'")
            .replace(['\u{201c}', '\u{201d}'], "\""),
    );
    if !related {
        return Err(ExplanationDropped::NotRelated);
    }
    if s.is_empty() {
        return Err(ExplanationDropped::NoSentence);
    }
    if s.split(' ').count() > 60 {
        return Err(ExplanationDropped::TooLong);
    }
    if quotes.is_empty() {
        return Err(ExplanationDropped::NoQuotes);
    }
    if quotes
        .iter()
        .any(|q| *q < 1 || usize::try_from(*q).map_or(true, |q| q > edge.evidence.len()))
    {
        return Err(ExplanationDropped::UnknownQuote);
    }
    // Text in quotation marks must be the papers' own words.
    let mut rest = s.as_str();
    while let Some(a) = rest.find('"') {
        let after = &rest[a + 1..];
        let Some(b) = after.find('"') else {
            break;
        };
        let inner = &after[..b];
        if inner.split(' ').count() >= 3 && !edge.evidence.iter().any(|e| found(&e.quote, inner)) {
            return Err(ExplanationDropped::MadeUpQuote);
        }
        rest = &after[b + 1..];
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use ep_connections_contract::{EvidenceSource, PaperId};

    use super::*;

    fn edge() -> Edge {
        let p = |n| PaperId::from_uuid(uuid::Uuid::from_u128(n));
        let q = |side, quote: &str| Evidence {
            side,
            source: EvidenceSource::Paper,
            paper: None,
            page: Some(1),
            quote: quote.into(),
            enhanced: false,
            edited: false,
            confirmed: false,
        };
        Edge {
            id: "e".into(),
            a: p(1),
            b: p(2),
            kind: EdgeKind::SameEquation,
            confidence: 0.6,
            channels: vec![],
            explanation: None,
            explanation_dropped: None,
            refused: vec![],
            shared: vec![ep_connections_contract::Shared {
                channel: Channel::Equation,
                name: "Laplace's equation".into(),
                a: None,
                b: Some("heat equation".into()),
                relation: None,
                steps: vec!["steady state".into()],
                unsure: false,
                cites: false,
                count: 0,
                score: 0.8,
                enhanced: false,
                edited: false,
                confirmed: false,
            }],
            evidence: vec![
                q(Side::A, "We solve Laplace's equation on the unit disk."),
                q(
                    Side::B,
                    "In the steady state the temperature obeys the heat equation without time.",
                ),
            ],
        }
    }

    #[test]
    fn the_prompt_says_what_the_link_stands_on_and_numbers_the_quotes() {
        let (user, data) = prompt(&edge());
        assert!(user.contains("same equation"));
        assert!(user.contains("- equation: Laplace's equation; paper B calls it heat equation"));
        assert!(data.starts_with("[1] (paper A) We solve"));
        assert!(data.contains("[2] (paper B)"));
    }

    #[test]
    fn the_answer_is_written_before_it_is_judged() {
        // A grammar fills the fields in the order of their names: the sentence, its quotes,
        // then the verdict.
        let at = |k: &str| SCHEMA.find(&format!("\"{k}\":{{")).unwrap();
        let mut names = vec!["shown", "quotes", "related", "explanation"];
        names.sort_unstable();
        assert_eq!(names, ["explanation", "quotes", "related", "shown"]);
        assert!(at("explanation") < at("quotes") && at("quotes") < at("related"));
        assert!(at("related") < at("shown"));
        assert!(CHECK_SCHEMA.find("reason") < CHECK_SCHEMA.find("shown"));
    }

    #[test]
    fn a_sentence_that_denies_the_link_is_heard() {
        for s in [
            "Paper A is about rivers and paper B about banks, so they are unrelated.",
            "The quotes don\u{2019}t show a common method.",
            "There is no direct connection between the two.",
            "The two MPCs are not the same: one is a protein, one a controller.",
        ] {
            assert!(denies(s), "{s}");
        }
        for s in [
            "Both solve Laplace's equation, though not on the same domain.",
            "Paper A extends the method of paper B, which has no noise term.",
            "Both use a filter; neither needs a mesh.",
        ] {
            assert!(!denies(s), "{s}");
        }
    }

    #[test]
    fn a_sentence_is_kept_only_when_it_rests_on_the_quotes_and_a_drop_says_why() {
        use ExplanationDropped as D;
        let e = edge();
        let good =
            "Both solve Laplace's equation: A on a disk, B as the steady state of heat conduction.";
        assert_eq!(checked(&e, true, good, &[1, 2]).as_deref(), Ok(good));
        assert_eq!(checked(&e, false, good, &[1, 2]), Err(D::NotRelated));
        assert_eq!(checked(&e, true, good, &[]), Err(D::NoQuotes));
        assert_eq!(checked(&e, true, good, &[3]), Err(D::UnknownQuote));
        assert_eq!(checked(&e, true, "  ", &[1]), Err(D::NoSentence));
        assert_eq!(
            checked(&e, true, &"word ".repeat(70), &[1]),
            Err(D::TooLong)
        );
        assert_eq!(
            checked(
                &e,
                true,
                "A writes \"we use finite elements everywhere\".",
                &[1]
            ),
            Err(D::MadeUpQuote)
        );
        assert!(
            checked(
                &e,
                true,
                "A says \"solve Laplace's equation on\" too.",
                &[1]
            )
            .is_ok()
        );
    }
}
