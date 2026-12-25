//! What a question needs before it is searched (plan 2026-12-12 B2): the paper as a whole, some
//! of its sections, or a fact; and words that find it. "What is the goal of this paper?" names
//! nothing the paper writes ("goal", "paper"): it needs the abstract, the introduction and the
//! conclusion, and searches for "aim", "objective", "we propose". Made by rules, so it works
//! without a model and is the same every time.

use ep_knowledge_contract::Role;

/// What to read and search for a question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// About the paper as a whole (goal, contribution, summary): its opening comes first.
    pub whole: bool,
    /// About the paper itself, not a concept: nothing is searched on the web.
    pub about_paper: bool,
    /// Sections to read, by what they do.
    pub roles: Vec<Role>,
    /// Searches written for what is needed (the question's own words come first).
    pub queries: Vec<String>,
    /// Words that mark the passages of those sections that answer it ("does not", "future"
    /// for limitations): such passages are read first.
    pub cues: Vec<String>,
}

/// One of the things a question asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// As it was asked: "How were the cases chosen?"
    pub text: String,
    /// What to search for: with the part before it when it only points to that ("why is it used").
    pub query: String,
}

/// Words a question begins with.
const ASKS: [&str; 17] = [
    "how", "what", "which", "why", "when", "where", "who", "whose", "whether", "does", "do", "did",
    "is", "are", "was", "were", "can",
];
/// Words between two parts of one question: "the difference between how … and how …".
const ONE: [&str; 8] = [
    "between", "both", "compare", "compared", "versus", "vs", "relation", "relate",
];
/// Words that point to something named before.
const POINTS: [&str; 10] = [
    "it", "its", "they", "them", "their", "this", "that", "these", "those", "he",
];
/// Most parts of a question that are looked at on their own.
const PARTS: usize = 4;

/// The things a question asks, when they are several: "What are the limits, and how were the cases
/// chosen?" are two; "The effect of heat and pressure on yield" is one. Empty when it is one.
#[must_use]
pub fn parts(question: &str) -> Vec<Part> {
    let bare = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let asks = |w: &str| ASKS.contains(&bare(w).as_str());
    let mut texts: Vec<String> = vec![];
    for sentence in question.split_inclusive(['?', '؟', ';']) {
        let words: Vec<&str> = sentence.split_whitespace().collect();
        // "The difference between how … and how …": said before the "and".
        let one = |to: usize| words[..to].iter().any(|w| ONE.contains(&bare(w).as_str()));
        let mut from = 0;
        for at in 1..words.len().saturating_sub(1) {
            // Three words on each side make a question; fewer ("how and why") are one, but
            // "which optimizer" before the "and" asks for a thing of its own.
            let thing = at - from == 2
                && ["which", "what", "whose"].contains(&bare(words[from]).as_str())
                && !asks(words[from + 1]);
            let joins = bare(words[at]) == "and"
                && !one(at)
                && asks(words[at + 1])
                && (at - from >= 3 || thing)
                && words.len() - at > 3;
            if joins {
                texts.push(words[from..at].join(" "));
                from = at + 1;
            }
        }
        let last = words[from..].join(" ");
        // "…? Please be brief." asks nothing more.
        let question = last.ends_with(['?', '؟']) || words.first().is_some_and(|w| asks(w));
        if question && words.len() - from >= 3 {
            texts.push(last);
        }
    }
    if texts.len() > PARTS {
        let rest = texts.split_off(PARTS - 1).join(" ");
        texts.push(rest);
    }
    if texts.len() < 2 {
        return vec![];
    }
    let mut out: Vec<Part> = vec![];
    for t in texts {
        let t = t.trim_end_matches([',', ';', '.', '?', '؟', ' ']);
        let mut c = t.chars();
        let text = c
            .next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default();
        let points = t
            .split_whitespace()
            .any(|w| POINTS.contains(&bare(w).as_str()));
        let query = match out.first() {
            Some(first) if points => format!("{text} ({})", first.text),
            _ => text.clone(),
        };
        out.push(Part {
            text: format!("{text}?"),
            query,
        });
    }
    out
}

/// Words of a question with the words that mark the passages answering it.
const CUES: &[(&[&str], &[&str])] = &[
    (
        &[
            "limitation",
            "limitations",
            "weakness",
            "weaknesses",
            "shortcoming",
            "shortcomings",
            "drawback",
            "drawbacks",
            "caveat",
            "caveats",
        ],
        &[
            "limitation",
            "does not",
            "do not",
            "not include",
            "not take into account",
            "future",
            "caveat",
            "beyond the scope",
            "however",
            "uncertain",
        ],
    ),
    (
        &["data", "dataset", "datasets", "sample", "participants"],
        &[
            "data",
            "dataset",
            "collected",
            "sample",
            "measured",
            "simulated",
        ],
    ),
];

/// Question words and words that name the paper rather than its content.
const FILLER: &[&str] = &[
    "what", "which", "who", "whom", "whose", "when", "where", "why", "how", "is", "are", "was",
    "were", "do", "does", "did", "the", "a", "an", "of", "in", "on", "for", "to", "this", "that",
    "these", "those", "paper", "papers", "study", "article", "work", "authors", "author", "they",
    "their", "them", "it", "its", "please", "can", "you", "me", "tell", "about", "here", "used",
    "use", "say", "said", "says", "main", "key", "and", "or", "with", "by", "from", "be", "there",
];

/// Words that ask about the paper as a whole, with the words the paper would use.
const WHOLE: &[(&str, &[&str])] = &[
    (
        "goal",
        &[
            "aim of this study",
            "objective",
            "we propose",
            "in this paper we",
        ],
    ),
    ("aim", &["aim of this study", "objective", "we propose"]),
    (
        "objective",
        &["objective", "aim of this study", "we propose"],
    ),
    (
        "purpose",
        &["purpose of this study", "objective", "we propose"],
    ),
    ("contribution", &["contributions", "we propose", "novel"]),
    ("novelty", &["novel", "contributions", "first to"]),
    ("new", &["novel", "contributions", "we propose"]),
    ("motivation", &["motivation", "however", "gap"]),
    ("summary", &["this study", "we find", "results show"]),
    ("summarize", &["this study", "we find", "results show"]),
    ("summarise", &["this study", "we find", "results show"]),
    ("about", &["this study", "we examine", "we propose"]),
    ("finding", &["results show", "we find", "conclusion"]),
    ("findings", &["results show", "we find", "conclusion"]),
    ("conclude", &["conclusion", "we conclude", "results show"]),
    ("conclusion", &["conclusion", "we conclude"]),
    ("conclusions", &["conclusion", "we conclude"]),
    ("takeaway", &["conclusion", "results show"]),
];

/// Words that name a section, with its roles and the words it would use.
const SECTIONS: &[(&[&str], &[Role], &[&str])] = &[
    (
        &["introduction", "intro", "background", "motivation"],
        &[Role::Introduction, Role::Background],
        &["introduction"],
    ),
    (
        &[
            "method",
            "methods",
            "methodology",
            "approach",
            "framework",
            "procedure",
            "design",
            "model",
        ],
        &[Role::Method],
        &["method", "approach", "model"],
    ),
    (
        &[
            "data",
            "dataset",
            "datasets",
            "sample",
            "participants",
            "survey",
        ],
        &[Role::Data, Role::Method],
        &["data", "dataset"],
    ),
    (
        &[
            "result",
            "results",
            "finding",
            "findings",
            "performance",
            "outcome",
            "outcomes",
        ],
        &[Role::Results],
        &["results"],
    ),
    (
        &[
            "discussion",
            "limitation",
            "limitations",
            "weakness",
            "weaknesses",
            "shortcoming",
            "shortcomings",
        ],
        &[Role::Discussion, Role::Conclusion],
        &[
            "limitations",
            "future research",
            "does not take into account",
        ],
    ),
    (
        &["conclusion", "conclusions", "conclude", "summary"],
        &[Role::Conclusion],
        &["conclusion"],
    ),
];

/// Words of a question, lower case, letters and digits.
fn words(q: &str) -> Vec<String> {
    q.split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The plan of a question.
#[must_use]
pub fn plan(question: &str) -> Plan {
    let ws = words(question);
    let low = question.to_lowercase();
    let mut p = Plan::default();
    let mut extra: Vec<String> = vec![];
    for w in &ws {
        if let Some((_, q)) = WHOLE.iter().find(|(k, _)| k == w) {
            p.whole = true;
            extra.extend(q.iter().map(|s| (*s).to_string()));
        }
        for (names, roles, q) in SECTIONS {
            if names.contains(&w.as_str()) {
                for r in *roles {
                    if !p.roles.contains(r) {
                        p.roles.push(*r);
                    }
                }
                extra.extend(q.iter().map(|s| (*s).to_string()));
            }
        }
    }
    for (names, cues) in CUES {
        if ws.iter().any(|w| names.contains(&w.as_str())) {
            p.cues.extend(cues.iter().map(|s| (*s).to_string()));
        }
    }
    // "What is new here?", "What is this paper about?"
    if low.contains("what is new") || low.contains("what's new") {
        p.whole = true;
    }
    if p.whole {
        for r in [Role::Introduction, Role::Conclusion] {
            if !p.roles.contains(&r) {
                p.roles.push(r);
            }
        }
    }
    let names_paper = [
        "this paper",
        "the paper",
        "this study",
        "the study",
        "this article",
        "this work",
        "the authors",
        "they ",
        "their ",
        " here",
    ]
    .iter()
    .any(|k| format!(" {low} ").contains(k));
    p.about_paper = p.whole || !p.roles.is_empty() || names_paper;
    // The question's own content words first, then the words the paper would use.
    let own: Vec<String> = ws
        .iter()
        .filter(|w| !FILLER.contains(&w.as_str()))
        .cloned()
        .collect();
    if !own.is_empty() {
        p.queries.push(own.join(" "));
    }
    for q in extra {
        if !p.queries.contains(&q) {
            p.queries.push(q);
        }
    }
    p.queries.truncate(4);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_question_stays_one() {
        for q in [
            "The effect of heat and pressure on yield",
            "What is the effect of heat and pressure on yield?",
            "How and why does it fail?",
            "What is and what does it do?",
            "What is the difference between how the first is trained and how the second is trained?",
            "Which data and models are used? Please be brief.",
            "What are the limits?",
            "",
        ] {
            assert_eq!(parts(q), [], "{q}");
        }
    }

    #[test]
    fn the_parts_of_a_question_are_told_apart() {
        let texts = |q: &str| parts(q).into_iter().map(|p| p.text).collect::<Vec<_>>();
        assert_eq!(
            texts("What are the limits, and how were the cases chosen?"),
            ["What are the limits?", "How were the cases chosen?"]
        );
        assert_eq!(
            texts("What is the main goal? Which data are used? Answer briefly."),
            ["What is the main goal?", "Which data are used?"]
        );
        assert_eq!(
            texts("Which optimizer and how many epochs were used?"),
            ["Which optimizer?", "How many epochs were used?"]
        );
        // What only points to the first part is searched with it.
        let p = parts("What is the attention mask and why is it needed?");
        assert_eq!(p[1].text, "Why is it needed?");
        assert_eq!(p[1].query, "Why is it needed (What is the attention mask?)");
        assert_eq!(
            texts("What is a? Who is b? Why is c so? How is d done? When is e due?").len(),
            4
        );
    }

    #[test]
    fn the_goal_of_a_paper_reads_its_opening_and_searches_its_words() {
        let p = plan("What is the goal of this paper?");
        assert!(p.whole && p.about_paper);
        assert!(p.roles.contains(&Role::Introduction) && p.roles.contains(&Role::Conclusion));
        assert!(
            p.queries.iter().any(|q| q.contains("aim")),
            "{:?}",
            p.queries
        );
        assert!(
            !p.queries.iter().any(|q| q.contains("paper")),
            "{:?}",
            p.queries
        );
    }

    #[test]
    fn section_words_name_the_sections_to_read() {
        assert_eq!(
            plan("What did they say in the introduction?").roles,
            vec![Role::Introduction, Role::Background]
        );
        assert_eq!(plan("What method was used?").roles, vec![Role::Method]);
        assert_eq!(
            plan("What data did they use?").roles,
            vec![Role::Data, Role::Method]
        );
        let lim = plan("What are the limitations?");
        assert!(lim.roles.contains(&Role::Discussion) && lim.about_paper);
        assert!(
            lim.cues.iter().any(|c| c == "does not"),
            "the passages saying what is not done come first"
        );
        assert!(plan("What is new here?").whole);
    }

    #[test]
    fn a_fact_question_keeps_its_words_and_a_concept_may_go_to_the_web() {
        let p =
            plan("How much cost saving can MPC-based control give compared to rule-based control?");
        assert!(!p.whole && p.roles.is_empty() && !p.about_paper);
        assert_eq!(
            p.queries[0],
            "much cost saving mpc-based control give compared rule-based control"
        );
        assert!(!plan("What is a Gaussian process?").about_paper);
    }
}
