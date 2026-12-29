//! What was said back about a paper: comments, replies, corrections and retractions. A title says
//! so with its first words ("Comment on …", "Reply to: …"), and whose it is with the rest: only
//! what names the paper's title or one of its authors is taken. Open reviews ("Reply on RC2") and
//! comments on other papers cite it just the same.

use ep_knowledge_contract::{Notice, NoticeKind, Work};
use ep_text::ids;
use serde_json::Value;

use crate::parse;

/// The words a title of each kind begins with; the longer ones first.
const CUES: &[(NoticeKind, &[&str])] = &[
    (
        NoticeKind::Reply,
        &[
            "authors reply to",
            "author reply to",
            "in reply to",
            "a reply to",
            "reply to",
            "authors response to",
            "author response to",
            "a response to",
            "response to",
            "responses to",
            "a rebuttal to",
            "rebuttal to",
            "rebuttal of",
        ],
    ),
    (
        NoticeKind::Comment,
        &[
            "a critical comment on",
            "critical comment on",
            "a comment on",
            "comment on",
            "comments on",
            "comment to",
            "a commentary on",
            "commentary on",
            "correspondence on",
            "letter to the editor on",
            "letter to the editor regarding",
            "letter to the editor",
            "letter regarding",
            "a critique of",
            "critique of",
            "a criticism of",
            "criticism of",
            "discussion of",
            "discussion on",
            "concerns about",
            "concerns regarding",
            "matters arising from",
        ],
    ),
    (
        NoticeKind::Concern,
        &["editorial expression of concern", "expression of concern"],
    ),
    (
        NoticeKind::Correction,
        &[
            "author correction",
            "publisher correction",
            "correction to",
            "correction for",
            "correction",
            "corrections to",
            "erratum to",
            "erratum for",
            "erratum",
            "corrigendum to",
            "corrigendum",
            "addendum to",
            "addendum",
        ],
    ),
    (
        NoticeKind::Retraction,
        &[
            "retraction notice to",
            "retraction note to",
            "retraction note",
            "retraction of",
            "retraction",
            "withdrawal of",
        ],
    ),
];

/// Lower-case words of letters and digits; "authors’" and "authors'" are "authors".
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace(['\'', '’'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The kind a title says it is, and the words after its cue.
fn cue(words: &[String]) -> Option<(NoticeKind, &[String])> {
    CUES.iter()
        .flat_map(|(kind, cues)| cues.iter().map(move |c| (*kind, *c)))
        .filter_map(|(kind, c)| {
            let n = c.split(' ').count();
            let begins = words.len() >= n && c.split(' ').zip(words).all(|(a, b)| a == b);
            begins.then(|| (n, kind, &words[n..]))
        })
        .max_by_key(|(n, _, _)| *n)
        .map(|(_, kind, rest)| (kind, rest))
}

/// What the words after a cue name, past "comment on" said again ("Response to comment on …").
fn named(mut rest: &[String]) -> &[String] {
    while let Some((_, more)) = cue(rest) {
        rest = more;
    }
    rest
}

/// Do these words hold the title, all or nearly?
fn holds_title(said: &[String], title: &[String]) -> bool {
    // A short title could stand in any other.
    if title.len() < 3 || said.len() < 3 {
        return !title.is_empty() && said == title;
    }
    let found = title.iter().filter(|w| said.contains(w)).count();
    let mine = said.iter().filter(|w| title.contains(w)).count();
    // The whole title, whatever stands around it; or a shortened one with nothing else.
    found * 10 >= title.len() * 9 || (mine * 10 >= said.len() * 9 && said.len() * 2 >= title.len())
}

/// The family name of an author: the last word, or what stands before a comma.
fn family(author: &str) -> Option<String> {
    let name = author.split(',').next().unwrap_or(author);
    words(name).pop().filter(|w| w.chars().count() >= 3)
}

/// Is one of `a`'s authors one of `b`'s, by family name and first letter?
fn share_author(a: &Work, b: &Work) -> bool {
    let of = |w: &Work| -> Vec<(String, Option<char>)> {
        w.authors
            .iter()
            .filter_map(|n| {
                let first = match n.split_once(',') {
                    Some((_, given)) => words(given).first()?.chars().next(),
                    None => words(n).first()?.chars().next(),
                };
                Some((family(n)?, first))
            })
            .collect()
    };
    let theirs = of(b);
    of(a).iter().any(|n| theirs.contains(n))
}

/// A year said with a name is the paper's, or next to it (online and in print).
fn of_its_year(paper: &Work, said: &[String]) -> bool {
    let year = said
        .iter()
        .filter(|w| w.len() == 4)
        .find_map(|w| w.parse::<u32>().ok());
    match (year, paper.year) {
        (Some(a), Some(b)) => a.abs_diff(b) <= 1,
        _ => true,
    }
}

/// What a citing work is to `paper`, by its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// It is about the paper.
    About(NoticeKind),
    /// The paper's own authors reply to a work of this title: it is a comment on the paper when
    /// it cites it.
    OwnReply(String),
}

/// What `found`, a work citing `paper`, says of it; `None` when it is about something else.
#[must_use]
pub fn said(paper: &Work, found: &Work) -> Option<Said> {
    let title = words(&found.title);
    let (kind, rest) = cue(&title)?;
    let target = named(rest);
    let by_name = || {
        paper
            .authors
            .iter()
            .filter_map(|a| family(a))
            .any(|f| target.contains(&f))
            // A name alone, not a title that has the word: "Comment on Smith et al. (2015)".
            && target.len() <= 8
            && of_its_year(paper, target)
    };
    if holds_title(target, &words(&paper.title)) || by_name() {
        return Some(Said::About(kind));
    }
    // "Reply to: <title of the critique>", by the authors themselves.
    let own = kind == NoticeKind::Reply && target.len() == rest.len() && rest.len() >= 3;
    (own && share_author(paper, found)).then(|| {
        let at = found.title.find([':', '“', '"', '‘']);
        let named = at.map_or(rest.join(" "), |i| found.title[i..].to_owned());
        let clean = named.trim_matches(|c: char| !c.is_alphanumeric());
        Said::OwnReply(clean.to_owned())
    })
}

/// Crossref's notices of a DOI: the records that say they update it.
#[must_use]
pub fn updates(doi: &str, answer: &Value) -> Vec<Notice> {
    let items = answer["message"]["items"].as_array();
    items
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let kind = x["update-to"]
                .as_array()?
                .iter()
                .filter(|u| u["DOI"].as_str().and_then(ids::doi).as_deref() == Some(doi))
                .find_map(|u| match u["type"].as_str()? {
                    "retraction" | "partial_retraction" | "withdrawal" | "removal" => {
                        Some(NoticeKind::Retraction)
                    }
                    "expression_of_concern" => Some(NoticeKind::Concern),
                    "correction" | "corrigendum" | "erratum" | "addendum" | "clarification" => {
                        Some(NoticeKind::Correction)
                    }
                    _ => None,
                })?;
            Some(Notice {
                kind,
                work: parse::crossref(x)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // tests stop loudly
    use super::*;

    fn work(title: &str, authors: &[&str]) -> Work {
        Work {
            title: title.into(),
            authors: authors.iter().map(|a| (*a).into()).collect(),
            ..Work::default()
        }
    }

    #[test]
    fn a_title_says_what_it_is_and_of_which_paper() {
        let mut paper = work(
            "RETRACTED: Clay tablets that store heat for a whole winter",
            &["Mara Oduya", "J. Lindqvist"],
        );
        paper.year = Some(2020);
        let of = |t: &str| said(&paper, &work(t, &["P. Stranger"]));
        for (title, kind) in [
            (
                "Comment on “Clay Tablets That Store Heat for a Whole Winter”",
                NoticeKind::Comment,
            ),
            (
                "Response to Comments on “Clay Tablets That Store Heat for a Winter”",
                NoticeKind::Reply,
            ),
            (
                "Erratum to: Clay tablets that store heat for a whole winter",
                NoticeKind::Correction,
            ),
            ("Comments on Oduya et al. (2019)", NoticeKind::Comment),
            (
                "Author Correction: Clay tablets that store heat for a whole winter",
                NoticeKind::Correction,
            ),
        ] {
            assert_eq!(of(title), Some(Said::About(kind)), "{title}");
        }
        for other in [
            "Reply on RC2",
            "Comments on Oduya et al. (2011)",
            "Response to heat in winter crops",
            "Comment on “How life changes a river”",
            "Response to comment on: “Bricks that cool a house”",
            "Correction",
            "Correction for multiple comparisons should be used",
            "Clay tablets that store heat: a review",
            "Commentaries and comments in ancient letters",
        ] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    #[test]
    fn the_authors_own_reply_names_the_critique() {
        let paper = work("Clay tablets that store heat", &["Mara Oduya"]);
        let title = "Reply to: Limits of measuring heat in clay";
        let critique = Said::OwnReply("Limits of measuring heat in clay".into());
        assert_eq!(said(&paper, &work(title, &["M. Oduya"])), Some(critique));
        assert_eq!(said(&paper, &work(title, &["Nora Oduya"])), None);
        // Their reply about another paper of theirs.
        let other = "Response to comment on: “Bricks that cool a house”";
        assert_eq!(said(&paper, &work(other, &["Mara Oduya"])), None);
    }
}
