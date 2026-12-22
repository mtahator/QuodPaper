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
/// claims taken from a source).
#[must_use]
pub fn prose(s: &str) -> String {
    let mut out = String::new();
    let mut skip: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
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
