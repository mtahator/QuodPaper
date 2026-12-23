//! Core of the Orchestration engine (docs/design/harness-2026-12-22.md): pure logic, no I/O.
//!
//! - [`route`]: which tools a question needs, by its words.
//! - [`cells`]: a table written out cell by cell.
//! - [`fit`]: how well a table fits a question.
#![deny(missing_docs)]

pub mod cells;
pub mod fit;
pub mod route;

/// Words that say nothing about what is asked. Not those of `ep_text::words`: here "equation" tells
/// ("the Burgers equation"), and "model" does not.
const STOP: &str = " a an the of in on at by for from to with and or as is are was were be been do does did how what which who when where why much many than then that this these those it its their there have has had can could would should give gives given say says said tell show shows shown between among into per each any all paper table tables figure value values number numbers reach reaches use uses used using model models method methods compare compared ";

/// Lower-case words and numbers of a text, their plural ending taken off.
fn words(text: &str) -> Vec<String> {
    ep_text::formulas::named(text)
        .split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty())
        .map(|w| {
            let plural = w.len() > 3 && w.ends_with('s') && !w.ends_with("ss");
            if plural { &w[..w.len() - 1] } else { w }.to_string()
        })
        .collect()
}

/// The words of a question that name things, each once.
fn telling(question: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for raw in ep_text::formulas::plain(question).split_whitespace() {
        let plain = raw
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if STOP.contains(&format!(" {plain} ")) {
            continue;
        }
        for w in words(raw) {
            if w.chars().count() > 1 && !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out
}
