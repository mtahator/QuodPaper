use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// A text for comparing: lower case, compatibility forms made plain ("ﬁ" → "fi"), accents out,
/// soft hyphens out, white space made one. "Schrödinger" and "SCHRODINGER" fold to the same.
#[must_use]
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    let plain = s
        .nfkd()
        .filter(|c| !is_combining_mark(*c) && *c != '\u{ad}')
        .flat_map(char::to_lowercase);
    for c in plain {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        // Letters that Unicode does not take apart.
        match c {
            'ł' => out.push('l'),
            'ø' => out.push('o'),
            'đ' => out.push('d'),
            'ı' => out.push('i'),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            _ if is_combining_mark(c) => {}
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn spellings_of_one_name_meet() {
        for (a, b) in [
            ("Schrödinger", "SCHRODINGER"),
            ("Šidák", "sidak"),
            ("Łukasiewicz", "lukasiewicz"),
            ("e\u{301}tude", "étude"),
            ("\u{fb01}nite  ele\u{ad}ment\n", "finite element"),
            ("İstanbul", "istanbul"),
        ] {
            assert_eq!(fold(a), fold(b), "{a} {b}");
        }
        assert_ne!(fold("Müller"), fold("Miller"));
        assert_eq!(fold("شبکه"), "شبکه");
    }
}
