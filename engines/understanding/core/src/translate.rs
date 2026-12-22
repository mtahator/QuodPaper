//! Translating a selection into English (P1.M7.UI.2): what code can check in a translation. The
//! numbers of the passage must all come back in it.

/// The numbers a text names, in order, in `ep_text`'s one spelling.
///
/// That rule leaves out digits written against a letter, as parts of a name ("CO2"). Persian,
/// Chinese and other scripts write numbers against their words, so those are set apart first.
#[must_use]
pub fn numbers_in(text: &str) -> Vec<String> {
    let mut apart = String::with_capacity(text.len());
    let mut before = ' ';
    for c in text.chars() {
        if c.is_numeric() && before.is_alphabetic() && joins_numbers(before) {
            apart.push(' ');
        }
        apart.push(c);
        before = c;
    }
    ep_text::numbers::numbers(&apart)
}

/// A letter of a script in which a number may be written against a word: Hebrew, Arabic, the
/// Indic and South-East Asian scripts, Chinese, Japanese, Korean.
fn joins_numbers(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{1cff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
}

/// Numbers of the passage that its translation lost.
#[must_use]
pub fn numbers_lost(source: &str, translation: &str) -> Vec<String> {
    let mut have = numbers_in(translation);
    let mut lost = vec![];
    for n in numbers_in(source) {
        if let Some(i) = have.iter().position(|h| *h == n) {
            have.remove(i);
        } else {
            lost.push(n);
        }
    }
    lost
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_the_passage_come_back_in_its_translation() {
        assert_eq!(
            numbers_in("Le taux est de 3,5 % en 2019 (n = 120)."),
            vec!["3.5", "2019", "120"]
        );
        assert_eq!(numbers_in("دمای ۲۵ درجه"), vec!["25"]);
        assert_eq!(numbers_in("提高了35%，دمای۲۵"), vec!["35", "25"]);
        assert_eq!(numbers_in("CO2 fell by 1,200 t"), vec!["1200"]);
        assert_eq!(
            numbers_lost("en 2019, 3,5 %", "in 2019, 3.5%"),
            Vec::<String>::new()
        );
        assert_eq!(
            numbers_lost("en 2019, 3,5 % et 12", "in 2019, 3.5%"),
            vec!["12"]
        );
    }
}
