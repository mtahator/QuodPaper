//! What journals print around a paper that is not its text: who wrote which part, who paid, where
//! the data are, conflicts of interest, ethics. Some papers give each a heading, others print them
//! in one run after the conclusion, or at the foot of the first page.

use crate::sentences;

/// How such a statement is called, at the beginning of its heading or of its first sentence.
const CALLED: &[&str] = &[
    "author contribution",
    "authors contribution",
    "author's contribution",
    "authors' contribution",
    "author information",
    "contributions of authors",
    "contribution of authors",
    "credit author",
    "credit statement",
    "credit taxonomy",
    "authorship contribution",
    "declaration of authorship",
    "funding",
    "financial support",
    "financial disclosure",
    "role of the funding source",
    "data availability",
    "data and code availability",
    "code availability",
    "code and data availability",
    "data accessibility",
    "data sharing",
    "availability of data",
    "availability of supporting data",
    "availability statement",
    "conflict of interest",
    "conflicts of interest",
    "competing interest",
    "competing financial interest",
    "declaration of competing",
    "declaration of conflicting",
    "declaration of interest",
    "declarations of interest",
    "declaration of generative ai",
    "disclosure statement",
    "disclosures",
    "ethics approval",
    "ethics statement",
    "ethical approval",
    "ethical statement",
    "ethics declaration",
    "ethical considerations",
    "institutional review board",
    "informed consent",
    "consent for publication",
    "consent to participate",
    "consent to publish",
    "acknowledgement",
    "acknowledgment",
    "publisher's note",
    "disclaimer/publisher",
    "reprints and permissions",
    "open access this article",
];

/// The parts authors are said to have in a paper (the `CRediT` list), written small.
const PARTS: &[&str] = &[
    "conceptualization",
    "conceptualisation",
    "data curation",
    "formal analysis",
    "funding acquisition",
    "investigation",
    "methodology",
    "project administration",
    "resources",
    "software",
    "supervision",
    "validation",
    "visualization",
    "visualisation",
    "original draft",
    "review & editing",
    "review and editing",
];

/// Small letters, one kind of apostrophe, and no number before them ("7. Funding").
fn plain(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| *c != '\u{ad}')
        .map(|c| if c == '’' { '\'' } else { c })
        .flat_map(char::to_lowercase)
        .collect();
    s.trim_start_matches(|c: char| !c.is_alphabetic())
        .to_owned()
}

/// Whether a heading is that of such a statement; one put together of several ("Funding · Data
/// availability") when all of them are.
#[must_use]
pub fn is_heading(title: &str) -> bool {
    let mut parts = title
        .split(" · ")
        .filter(|p| !p.trim().is_empty())
        .peekable();
    parts.peek().is_some()
        && parts.all(|p| {
            let p = plain(p);
            // "Funding of public research in three countries" is a subject.
            p.split_whitespace().count() <= 9
                && CALLED.iter().any(|c| {
                    p.strip_prefix(c).is_some_and(|rest| {
                        *c != "funding"
                            || matches!(
                                rest.trim(),
                                "" | "statement" | "information" | "source" | "sources"
                            )
                            || rest.starts_with([':', '.'])
                    })
                })
        })
}

/// Whether a sentence begins such a statement: its name, then what it says after a colon or a
/// full stop ("Funding: This research was", "Conflicts of Interest The authors declare").
fn begins(sentence: &str) -> bool {
    let s = plain(sentence);
    CALLED.iter().any(|c| {
        s.strip_prefix(c).is_some_and(|rest| {
            // The rest of its name: "statement", "s", "and sharing".
            let name: String = rest.chars().take(40).collect();
            name.trim().is_empty()
                || name
                    .split_once(':')
                    .is_some_and(|(n, _)| n.split_whitespace().count() <= 4)
                || name
                    .split_once('.')
                    .is_some_and(|(n, _)| matches!(n.trim(), "" | "s" | "statement"))
                || rest
                    .trim_start_matches("s ")
                    .trim_start_matches(" statement ")
                    .trim_start()
                    .starts_with("the author")
        })
    })
}

/// Whether a sentence only says which author did what: three parts of the list or more.
fn who_did_what(sentence: &str) -> bool {
    let s = plain(sentence).replace(['–', '—'], "-");
    PARTS.iter().filter(|p| s.contains(*p)).count() >= 3
}

/// A text without the statements in it. `late`: it stands in the last part of the paper, where
/// what follows a statement is another one, up to the end of the text; at the foot of a first page
/// only the sentence itself goes. None when there is none.
#[must_use]
pub fn without(text: &str, late: bool) -> Option<String> {
    let mut out = String::new();
    let mut left = false;
    for at in sentences(text) {
        let s = &text[at.clone()];
        if begins(s) {
            left = true;
            if late {
                break;
            }
            continue;
        }
        if who_did_what(s) {
            left = true;
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(s.trim());
    }
    left.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_of_statements() {
        for t in [
            "Author Contributions",
            "CRediT authorship contribution statement",
            "Funding",
            "7. Funding",
            "Funding · Data availability",
            "Data Availability Statement",
            "Availability of data and materials",
            "Conflicts of Interest",
            "Declaration of competing interest",
            "Ethics approval and consent to participate",
            "Informed Consent Statement",
            "Acknowledgements",
        ] {
            assert!(is_heading(t), "{t}");
        }
        for t in [
            "",
            "Methods",
            "Funding of public research in three countries",
            "Validation of the software",
            "Conclusion · Funding",
            "Formal analysis of the protocol",
            "The ethics of machine decisions",
        ] {
            assert!(!is_heading(t), "{t}");
        }
    }

    #[test]
    fn a_run_of_statements_after_the_conclusion_goes() {
        let text = "The river carries less sand than before. Further work is needed. Author Contributions: \
                    Conceptualization, A.B.; methodology, A.B. and C.D.; writing—original draft, C.D. \
                    Funding: This research received no external funding. Data Availability Statement: \
                    Data are given on request. Conflicts of Interest: The authors declare none.";
        assert_eq!(
            without(text, true).as_deref(),
            Some("The river carries less sand than before. Further work is needed.")
        );
        let foot =
            "Sand is carried by rivers. Funding: The work was paid by a fund. We measure how much.";
        assert_eq!(
            without(foot, false).as_deref(),
            Some("Sand is carried by rivers. We measure how much.")
        );
    }

    #[test]
    fn who_did_what_goes_and_the_text_of_the_paper_stays() {
        let roles =
            "A. Bee: Writing – review & editing, Supervision, Formal analysis, Data curation.";
        assert_eq!(without(roles, false).as_deref(), Some(""));
        for text in [
            "A formal analysis of the protocol follows. The software is validated.",
            "Funding agencies differ. Funding of rivers was low in all years.",
            "The methodology rests on an investigation of sand. Data curation took a year.",
            "Ethical approval processes differ between hospitals and take long to end.",
        ] {
            assert_eq!(without(text, true), None, "{text}");
        }
    }
}
