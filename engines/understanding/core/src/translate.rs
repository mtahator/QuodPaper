//! Translating a selection into English (P1.M7.UI.2): what code can check in a translation. The
//! numbers of the passage must all come back in it.

/// The numbers written in a text (digits with their decimal point or comma), in order.
#[must_use]
pub fn numbers_in(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let digit = c.is_ascii_digit()
            || ('\u{06f0}'..='\u{06f9}').contains(&c)
            || ('\u{0660}'..='\u{0669}').contains(&c);
        let joins = (c == '.' || c == ',' || c == '\u{066b}')
            && !cur.is_empty()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if digit {
            cur.push(western(c));
        } else if joins {
            cur.push('.');
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Persian and Arabic digits as 0–9.
fn western(c: char) -> char {
    let base = match c {
        '\u{06f0}'..='\u{06f9}' => 0x06f0,
        '\u{0660}'..='\u{0669}' => 0x0660,
        _ => return c,
    };
    char::from_digit(u32::from(c) - base, 10).unwrap_or(c)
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
