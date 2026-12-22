//! Which tools a question needs, by its words. A question no rule knows needs none of these: the
//! passages answer it.

/// Name of the tool for passages.
pub const SEARCH: &str = "search";
/// Name of the tool for words as written.
pub const EXACT: &str = "exact";
/// Name of the tool for tables.
pub const TABLE: &str = "table";
/// Name of the tool that computes from a table.
pub const COMPUTE: &str = "compute";
/// Name of the tool for definitions.
pub const DEFINE: &str = "define";

/// Words of a question whose answer is a number or a row of a table.
const NUMBERS: &[&str] = &[
    "how much",
    "how many",
    "how long",
    "how large",
    "how high",
    "how low",
    "how fast",
    "how big",
    "error",
    "accuracy",
    "accuracies",
    "score",
    "mae",
    "rmse",
    "mse",
    "average",
    "the mean",
    "percent",
    "percentage",
    "ratio",
    "difference",
    "compare",
    "comparison",
    "hyperparameter",
    "optimizer",
    "neurons",
    "epochs",
    "correlation",
    "table",
];
/// Words that may ask for a number ("the training time") or not ("at the same time").
const PERHAPS: &[&str] = &["cost", "layers", "parameters", "rate", "size", "time"];
/// Words that ask for something no single cell says.
const COMPUTED: &[&str] = &[
    "difference",
    "ratio",
    "times larger",
    "times smaller",
    "times higher",
    "times lower",
    "times as",
    "average of",
    "sum of",
    "total of",
    "best",
    "worst",
    "lowest",
    "highest",
    "largest",
    "smallest",
    "biggest",
    "fewest",
    "longest",
    "shortest",
    "fastest",
    "slowest",
    "how much more",
    "how much less",
    "how much lower",
    "how much higher",
    "how much longer",
    "how much shorter",
    "how much larger",
    "how much smaller",
    "how much better",
    "how much worse",
    "how many more",
    "how many times",
    "how much does",
    "increase from",
    "decrease from",
];
/// What a definition is asked with, and what may follow the term.
const ASKS: &[&str] = &[
    "what is meant by ",
    "what does ",
    "what do ",
    "what is ",
    "what are ",
    "define ",
    "definition of ",
    "meaning of ",
];
const ENDS: &[&str] = &[" stand for", " mean", " refer to", " stands for", " means"];
/// Longest term, in words.
const TERM: usize = 4;

/// A tool to use, and what to ask of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The tool.
    pub tool: &'static str,
    /// The question, or the term or words in it.
    pub query: String,
    /// The question surely needs it: when nothing is found, it is worth asking the model for
    /// another tool.
    pub sure: bool,
}

fn has(low: &str, words: &[&str]) -> bool {
    let padded: String = std::iter::once(' ')
        .chain(
            low.chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' }),
        )
        .chain(std::iter::once(' '))
        .collect();
    let padded = ep_text::squash(&padded);
    let padded = format!(" {padded} ");
    words
        .iter()
        .any(|w| padded.contains(&format!(" {w} ")) || padded.contains(&format!(" {w}s ")))
}

/// The term whose meaning is asked: "What does PINN stand for?" → "PINN".
#[must_use]
pub fn term(question: &str) -> Option<String> {
    let q = question.trim().trim_end_matches(['?', '.', ' ']);
    let low = q.to_lowercase();
    if low.len() != q.len() {
        return None;
    }
    let ask = ASKS.iter().find(|a| low.starts_with(**a))?;
    let rest = &q[ask.len()..];
    let end = ENDS.iter().find(|e| low.ends_with(**e));
    let asks_meaning = matches!(
        ask.trim(),
        "define" | "definition of" | "meaning of" | "what is meant by"
    );
    let rest = match end {
        Some(e) if rest.len() > e.len() => &rest[..rest.len() - e.len()],
        _ if ask.starts_with("what do") => return None,
        _ => rest,
    };
    let bare = rest
        .trim()
        .trim_start_matches("the term ")
        .trim_matches(['"', '\'', '“', '”']);
    let first = bare.split_whitespace().next()?.to_lowercase();
    // "What is the error of X" asks for a value, "What is a PINN" for a meaning.
    if !asks_meaning && end.is_none() && first == "the" {
        return None;
    }
    let bare = if matches!(first.as_str(), "a" | "an" | "the") {
        bare[first.len()..].trim()
    } else {
        bare
    };
    let n = bare.split_whitespace().count();
    (n > 0 && n <= TERM).then(|| bare.to_string())
}

/// The tools a question needs, in the order they are used.
#[must_use]
pub fn route(question: &str) -> Vec<Choice> {
    let low = question.to_lowercase();
    let ask = |tool, query: &str| Choice {
        tool,
        query: query.to_string(),
        sure: true,
    };
    let mut out = vec![];
    if let Some(t) = term(question) {
        out.push(ask(DEFINE, &t));
    }
    for q in ep_text::words::quoted(question).iter().take(2) {
        out.push(ask(EXACT, q));
    }
    let computed = has(&low, COMPUTED);
    if computed || has(&low, NUMBERS) {
        out.push(ask(TABLE, question));
    } else if has(&low, PERHAPS) {
        out.push(Choice {
            sure: false,
            ..ask(TABLE, question)
        });
    }
    if computed {
        out.push(ask(COMPUTE, question));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools(q: &str) -> Vec<&'static str> {
        route(q).into_iter().map(|c| c.tool).collect()
    }

    #[test]
    fn a_question_on_numbers_asks_the_tables() {
        assert_eq!(tools("What errors do MLP and PhysNet reach?"), [TABLE]);
        assert_eq!(
            tools("Which architecture has the lowest error for room temperature?"),
            [TABLE, COMPUTE]
        );
        assert_eq!(
            tools("How much lower is the error of PhysNet than of the MLP?"),
            [TABLE, COMPUTE]
        );
    }

    #[test]
    fn everyday_words_are_no_sure_sign_of_a_number() {
        assert_eq!(tools("How does the method work?"), Vec::<&str>::new());
        assert_eq!(
            tools("What does the author mean by robustness?"),
            Vec::<&str>::new()
        );
        // Perhaps: the tables are looked at, but nothing more is spent on it.
        let c = route("What batch size and learning rate were used for PhysNet?");
        assert_eq!((c[0].tool, c[0].sure), (TABLE, false));
        let c = route("What is the MAE of PhysNet for the hidden state?");
        assert_eq!((c[0].tool, c[0].sure), (TABLE, true));
    }

    #[test]
    fn a_question_on_a_meaning_asks_for_the_definition() {
        assert_eq!(term("What does PINN stand for?").as_deref(), Some("PINN"));
        assert_eq!(
            term("What is a Markov decision process?").as_deref(),
            Some("Markov decision process")
        );
        assert_eq!(term("What is the room temperature of the MLP?"), None);
        assert_eq!(term("What does the model use to learn?"), None);
        assert_eq!(tools("Define thermal mass"), [DEFINE]);
    }

    #[test]
    fn quoted_words_are_looked_up_as_written() {
        let c = route("Where do they write \"hidden state\"?");
        assert_eq!(c[0].tool, EXACT);
        assert_eq!(c[0].query, "hidden state");
    }

    #[test]
    fn a_question_no_rule_knows_needs_no_tool() {
        assert_eq!(
            tools("Why do the authors guide the network with physics?"),
            Vec::<&str>::new()
        );
        assert_eq!(term(""), None);
    }
}
