//! What a line of a Markdown answer says, without its marks.

/// The mark a Markdown line starts with (indent, quote, bullet, number, task box) and the rest.
#[must_use]
pub fn line_mark(line: &str) -> (&str, &str) {
    let b = line.as_bytes();
    let mut i = 0;
    let skip_spaces = |i: &mut usize| {
        while *i < b.len() && b[*i] == b' ' {
            *i += 1;
        }
    };
    skip_spaces(&mut i);
    while i < b.len() && b[i] == b'>' {
        i += 1;
        skip_spaces(&mut i);
    }
    if i + 1 < b.len() && matches!(b[i], b'-' | b'*' | b'+') && b[i + 1] == b' ' {
        i += 2;
    } else {
        let d = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if d > 0
            && d < 4
            && i + d + 1 < b.len()
            && matches!(b[i + d], b'.' | b')')
            && b[i + d + 1] == b' '
        {
            i += d + 2;
        }
    }
    let rest = &line[i..];
    for box_ in ["[ ] ", "[x] ", "[X] "] {
        if rest.starts_with(box_) {
            i += 4;
        }
    }
    line.split_at(i)
}

/// What a sentence says in words: formulas and inline code taken out (their digits are not
/// claims taken from a source). A value written as a formula, `$0.209^\circ$`, is a claim: it
/// stays, without its dollar signs.
#[must_use]
pub fn prose(s: &str) -> String {
    let mut out = String::new();
    let mut skip: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if skip.is_none() && c == '$' {
            let rest: String = chars.clone().collect();
            if let Some(value) = value_formula(&rest) {
                out.push_str(value);
                chars.nth(value.chars().count());
                continue;
            }
        }
        match skip {
            Some(end) => {
                if c == end {
                    skip = None;
                    if end == '$' && chars.peek() == Some(&'$') {
                        chars.next();
                    }
                }
            }
            None if c == '`'
                || (c == '$'
                    && chars
                        .peek()
                        .is_some_and(|n| !n.is_ascii_digit() && *n != ' ')) =>
            {
                skip = Some(c);
                if c == '$' && chars.peek() == Some(&'$') {
                    chars.next();
                }
            }
            None => out.push(c),
        }
    }
    out
}

/// The inside of a formula that starts with a digit, given what follows its first dollar sign.
/// "$5 and $6" are prices: a formula's last sign follows no space and stands before no digit.
fn value_formula(rest: &str) -> Option<&str> {
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (inside, after) = rest.split_once('$')?;
    let closes = !inside.ends_with(char::is_whitespace)
        && !after.starts_with(|c: char| c.is_ascii_digit() || c == '$');
    closes.then_some(inside)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_written_as_formulas_are_claims() {
        assert_eq!(
            prose(r"MLP = $0.209^\circ$, PhysNet = $0.226$ for $T_r$."),
            r"MLP = 0.209^\circ, PhysNet = 0.226 for ."
        );
        assert_eq!(
            prose(r"about $6.99 \times 10^{-3}$."),
            r"about 6.99 \times 10^{-3}."
        );
        assert_eq!(prose("It is $5 and $6 a day."), "It is $5 and $6 a day.");
        assert_eq!(prose("From $5-$6 to `x1`."), "From $5-$6 to .");
    }
}
