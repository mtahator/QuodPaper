//! Translating a selection into English (P1.M7.UI.2): what code can check in a translation. The
//! numbers of the passage must all come back in it.

use ep_text::numbers::numbers;

/// The digits of Persian and Arabic as those of English, with their marks: `۰٫۵` is `0.5`,
/// `۱۲٬۳۴۵` is `12,345` and `۴۰٪` is `40%`. A model leaves some of them as they were.
#[must_use]
pub fn latin_digits(text: &str) -> String {
    let digit = |c: char| match c {
        '\u{6f0}'..='\u{6f9}' => char::from_digit(c as u32 - 0x6f0, 10),
        '\u{660}'..='\u{669}' => char::from_digit(c as u32 - 0x660, 10),
        _ => None,
    };
    let chars: Vec<char> = text.chars().collect();
    let is_digit = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_digit() || digit(*c).is_some());
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        let between = i > 0 && is_digit(chars.get(i - 1)) && is_digit(chars.get(i + 1));
        out.push(match c {
            '\u{66b}' if between => '.',
            '\u{66c}' if between => ',',
            '\u{66a}' => '%',
            c => digit(*c).unwrap_or(*c),
        });
    }
    out
}

/// Numbers of the passage that its translation lost.
#[must_use]
pub fn numbers_lost(source: &str, translation: &str) -> Vec<String> {
    let mut have = numbers(&latin_digits(translation));
    let mut lost = vec![];
    for n in numbers(&latin_digits(source)) {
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
            numbers("Le taux est de 3,5 % en 2019 (n = 120)."),
            vec!["3.5", "2019", "120"]
        );
        assert_eq!(numbers("دمای ۲۵ درجه"), vec!["25"]);
        assert_eq!(numbers("提高了35%，دمای۲۵"), vec!["35", "25"]);
        assert_eq!(numbers("CO2 fell by 1,200 t"), vec!["1200"]);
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
