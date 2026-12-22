//! Translating a selection into English (P1.M7.UI.2): what code can check in a translation. The
//! numbers of the passage must all come back in it.

use ep_text::numbers::numbers;

/// Numbers of the passage that its translation lost.
#[must_use]
pub fn numbers_lost(source: &str, translation: &str) -> Vec<String> {
    let mut have = numbers(translation);
    let mut lost = vec![];
    for n in numbers(source) {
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
