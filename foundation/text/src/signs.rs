//! Signs that were broken on their way: UTF-8 read as Windows-1252 (`â€™` for `’`) and web
//! writing left in a text (`&amp;` for `&`). Sources of titles and journals do both.
//!
//! Limits, on purpose: only the commonest beginnings are known (Western letters, Greek, quotation marks
//! and dashes). Broken letters that start with `Ä` or `Å` (Polish, Czech, Turkish), Cyrillic, Arabic
//! script and ligatures such as `ﬁ` stay broken, since `Ä` and `Å` are letters of right text too. And
//! right text in capitals can change where `Ã`, `Â`, `Î` or `Ï` stands just before a dash or a
//! quotation mark: `Ã–` is read as a broken `Ö`.

/// The byte a character stands for in Windows-1252, when it is one of the upper half.
fn byte(c: char) -> Option<u8> {
    const UPPER: [(char, u8); 27] = [
        ('€', 0x80),
        ('‚', 0x82),
        ('ƒ', 0x83),
        ('„', 0x84),
        ('…', 0x85),
        ('†', 0x86),
        ('‡', 0x87),
        ('ˆ', 0x88),
        ('‰', 0x89),
        ('Š', 0x8a),
        ('‹', 0x8b),
        ('Œ', 0x8c),
        ('Ž', 0x8e),
        ('‘', 0x91),
        ('’', 0x92),
        ('“', 0x93),
        ('”', 0x94),
        ('•', 0x95),
        ('–', 0x96),
        ('—', 0x97),
        ('˜', 0x98),
        ('™', 0x99),
        ('š', 0x9a),
        ('›', 0x9b),
        ('œ', 0x9c),
        ('ž', 0x9e),
        ('Ÿ', 0x9f),
    ];
    match u32::from(c) {
        n @ 0x80..=0xff => u8::try_from(n).ok(),
        _ => UPPER.iter().find(|(u, _)| *u == c).map(|(_, b)| *b),
    }
}

/// The sign that starts `rest` broken, and the bytes of `rest` it took. Only the beginnings that
/// hardly any language writes: `Ã` and `Â` before a sign, `Î` and `Ï` (Greek), `â€` and its kin.
fn broken(rest: &str) -> Option<(char, usize)> {
    let mut chars = rest.chars();
    let first = chars.next()?;
    let more = match first {
        'Ã' | 'Â' | 'Î' | 'Ï' => 1,
        'â' => 2,
        _ => return None,
    };
    let mut bytes = vec![byte(first)?];
    let mut taken = first.len_utf8();
    for c in chars.take(more) {
        // A closing quotation mark after a capital is a quotation mark.
        if c == '»' {
            return None;
        }
        bytes.push(byte(c)?);
        taken += c.len_utf8();
    }
    let c = std::str::from_utf8(&bytes).ok()?.chars().next()?;
    Some((c, taken))
}

/// The sign written as `&amp;`, `&#39;` or `&#x27;` at the start of `rest`, and its length.
fn written(rest: &str) -> Option<(char, usize)> {
    let end = rest.char_indices().take(10).find(|(_, c)| *c == ';')?.0;
    let name = rest.get(1..end)?;
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "rsquo" => '’',
        "lsquo" => '‘',
        "rdquo" => '”',
        "ldquo" => '“',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(code).filter(|c| !c.is_control())?
        }
    };
    Some((c, end + 1))
}

/// The text with its broken signs put right; a text without any stays as it is.
#[must_use]
pub fn repaired(s: &str) -> String {
    let mut text = s.to_string();
    // Some texts were broken twice (`&amp;amp;`).
    for _ in 0..2 {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while let Some(c) = text[at..].chars().next() {
            let rest = &text[at..];
            let found = if c == '&' {
                written(rest)
            } else {
                broken(rest)
            };
            let (c, taken) = found.unwrap_or((c, c.len_utf8()));
            out.push(c);
            at += taken;
        }
        if out == text {
            break;
        }
        text = out;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::repaired;

    #[test]
    fn broken_signs_are_repaired() {
        for (broken, right) in [
            ("Earthâ€™s climate", "Earth’s climate"),
            ("wind â€“ and sun", "wind – and sun"),
            ("a â€œwordâ€\u{9d} here", "a “word” here"),
            ("MÃ¼ller", "Müller"),
            ("CafÃ©", "Café"),
            ("5 Â°C", "5 °C"),
            ("Î±-synuclein", "α-synuclein"),
            ("Energy &amp; Buildings", "Energy & Buildings"),
            ("Energy &amp;amp; Buildings", "Energy & Buildings"),
            ("Earth&#39;s, Earth&#x27;s", "Earth's, Earth's"),
        ] {
            assert_eq!(repaired(broken), right);
        }
    }

    #[test]
    fn right_text_stays_as_it_is() {
        for right in [
            "Énergie: l’été à São Paulo, «café»…",
            "ÂGE ET ÎLE",
            "«SÃO»",
            "انرژی باد و خورشید",
            "R&D; Smith & Co; a&b;",
            "x < y && y > z",
            "Größe, 5 °C, α-synuclein",
            "",
        ] {
            assert_eq!(repaired(right), right);
        }
    }
}
