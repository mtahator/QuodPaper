//! Whether a paper uses a method or only names it (contract: *Used or only mentioned*): read off
//! the sentences that name it and the parts of the paper they stand in, without a model.

use ep_connections_contract::profile::{ParagraphRole, Usage};

use crate::names;

/// What the authors do with a method.
const DOING: &[&str] = &[
    "use",
    "used",
    "uses",
    "using",
    "apply",
    "applied",
    "applying",
    "employ",
    "employed",
    "employing",
    "adopt",
    "adopted",
    "implement",
    "implemented",
    "implementing",
    "propose",
    "proposed",
    "proposing",
    "develop",
    "developed",
    "introduce",
    "introduced",
    "extend",
    "extended",
    "train",
    "trained",
    "solve",
    "solved",
    "compute",
    "computed",
    "calculated",
    "perform",
    "performed",
    "conduct",
    "conducted",
    "fit",
    "fitted",
    "estimate",
    "estimated",
    "formulate",
    "formulated",
    "construct",
    "constructed",
    "derive",
    "derived",
    "carried",
    "utilize",
    "utilized",
    "utilise",
    "utilised",
    "leverage",
    "leveraged",
    "combine",
    "combined",
    "obtained",
    "analyzed",
    "analysed",
    "measured",
    "simulated",
    "discretized",
    "discretised",
    "decomposed",
    "sampled",
    "assessed",
    "classified",
    "modelled",
    "modeled",
    "minimized",
    "minimised",
    "maximized",
    "maximised",
    "evaluated",
    "tested",
    "processed",
    "treated",
];

/// Words by which the authors speak of themselves.
const OURS: &[&str] = &["we", "our", "ours"];

/// Words that set a method apart from what is done here, or say only that it may be done.
const APART: &[&str] = &[
    "unlike",
    "instead",
    "without",
    "baseline",
    "baselines",
    "compare",
    "compared",
    "comparison",
    "comparing",
    "outperform",
    "outperforms",
    "outperformed",
    "whereas",
    "avoid",
    "avoids",
    "avoiding",
    "alternative",
    "alternatively",
];

/// Words that make it doubtful, unless the authors say that they do it.
const DOUBT: &[&str] = &[
    "not", "cannot", "could", "might", "may", "future", "against",
];

/// Words of what others do.
const OTHERS: &[&str] = &[
    "widely",
    "commonly",
    "traditionally",
    "popular",
    "previous",
    "previously",
    "recently",
    "existing",
    "literature",
    "researchers",
    "authors",
    "they",
];

/// What one sentence says of a method it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Says {
    /// The authors do it.
    Done,
    /// Others do it, or it is what this paper sets itself apart from.
    Apart,
    /// Neither.
    Nothing,
}

/// The parts that tell what was done.
fn of_the_work(r: ParagraphRole) -> bool {
    matches!(
        r,
        ParagraphRole::Method | ParagraphRole::Data | ParagraphRole::Results
    )
}

/// What a sentence says of the methods it names.
pub(crate) fn says(sentence: &str, role: ParagraphRole, cites: bool) -> Says {
    let words = names::words(sentence);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    let pair = |a: &str, b: &str| words.windows(2).any(|w| w[0] == a && w[1] == b);
    let refused = pair("did", "not") || pair("do", "not") || pair("does", "not");
    if has(APART) || pair("rather", "than") || refused {
        return Says::Apart;
    }
    let ours = has(OURS)
        || ["paper", "work", "study", "article", "thesis"]
            .iter()
            .any(|w| pair("this", w) || pair("present", w));
    if ours && has(DOING) {
        return Says::Done;
    }
    if has(OTHERS) || has(DOUBT) || pair("et", "al") || pair("has", "been") || pair("have", "been")
    {
        return Says::Apart;
    }
    let passive = ["is", "are", "was", "were"]
        .iter()
        .any(|v| words.iter().any(|w| w == v));
    let told_here = of_the_work(role) || role == ParagraphRole::Abstract;
    // Written down as a formula where the work is told ("the optimal control u of problem (3) is
    // u = …"), it is what the paper works with.
    if of_the_work(role) && !cites && sentence.contains(" = ") {
        return Says::Done;
    }
    if passive && has(DOING) && told_here && (!cites || role == ParagraphRole::Method) {
        return Says::Done;
    }
    Says::Nothing
}

/// What all the sentences of a paper that name a method say together.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tally {
    done: bool,
    /// Sentences in the parts that tell what was done, but those that set it apart.
    at_work: u32,
    /// A sentence that leaves it open: neither in an introduction nor about others.
    open: bool,
}

impl Tally {
    pub(crate) fn add(&mut self, says: Says, role: ParagraphRole) {
        match says {
            Says::Done => self.done = true,
            Says::Apart => {}
            Says::Nothing => {
                // What an abstract names without setting it apart is what the paper is about.
                self.done |= role == ParagraphRole::Abstract;
                self.at_work += u32::from(of_the_work(role));
                self.open |= !matches!(
                    role,
                    ParagraphRole::Introduction
                        | ParagraphRole::Background
                        | ParagraphRole::Discussion
                );
            }
        }
    }

    /// Words that tell nothing (a table read as text, a title page): it stays open.
    pub(crate) const fn unread(&mut self) {
        self.open = true;
    }

    /// The verdict.
    pub(crate) const fn usage(self) -> Usage {
        if self.done || self.at_work >= 3 {
            Usage::Used
        } else if self.open {
            Usage::Unclear
        } else {
            Usage::Mentioned
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ParagraphRole::{Abstract, Background, Introduction, Method, Results};

    #[test]
    fn a_sentence_tells_who_does_it() {
        for (text, role, want) in [
            (
                "We use kernel ridge regression to fit the yields.",
                Introduction,
                Says::Done,
            ),
            (
                "In this study, thematic analysis was conducted twice.",
                Introduction,
                Says::Done,
            ),
            (
                "Samples were analysed by gas chromatography.",
                Method,
                Says::Done,
            ),
            (
                "Gas chromatography is used for such samples.",
                Introduction,
                Says::Nothing,
            ),
            (
                "We used the solver of Marsh et al. for the flow.",
                Method,
                Says::Done,
            ),
            ("We did not use kriging.", Method, Says::Apart),
            ("Marsh et al. used gas chromatography.", Method, Says::Apart),
            (
                "We compared our approach with kriging.",
                Results,
                Says::Apart,
            ),
            (
                "Unlike kriging, our approach uses no covariance.",
                Abstract,
                Says::Apart,
            ),
            (
                "Kriging has been applied to rainfall.",
                Introduction,
                Says::Apart,
            ),
            (
                "Kriging gives the best linear estimate.",
                Method,
                Says::Nothing,
            ),
            (
                "The kriging estimate of the field (4) is z = k q + r.",
                Results,
                Says::Done,
            ),
            (
                "The kriging estimate of a field is z = k q + r.",
                Introduction,
                Says::Nothing,
            ),
        ] {
            assert_eq!(says(text, role, false), want, "{text}");
        }
    }

    #[test]
    fn the_parts_of_a_paper_weigh_together() {
        let of = |all: &[(Says, ParagraphRole)]| {
            let mut t = Tally::default();
            for (s, r) in all {
                t.add(*s, *r);
            }
            t.usage()
        };
        let n = Says::Nothing;
        assert_eq!(of(&[(n, Introduction), (n, Background)]), Usage::Mentioned);
        assert_eq!(of(&[(n, Introduction), (n, Method)]), Usage::Unclear);
        assert_eq!(of(&[(n, Method); 3]), Usage::Used);
        assert_eq!(of(&[(Says::Apart, Results); 5]), Usage::Mentioned);
        assert_eq!(
            of(&[(n, Introduction), (Says::Done, Introduction)]),
            Usage::Used
        );
    }
}
