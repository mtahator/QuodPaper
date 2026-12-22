//! The marks with which an answer cites numbered evidence.

/// The numbers an answer cites: `[3]`, `[2, 5]`, `[2-4]`, `[2–4]`, in order, each once.
#[must_use]
pub fn cites(answer: &str) -> Vec<u32> {
    let mut out: Vec<u32> = vec![];
    for inner in brackets(answer) {
        for part in inner.split(',') {
            let part = part.trim();
            if let Some((a, b)) = part.split_once(['-', '–']) {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>())
                    && a <= b
                    && b - a < 20
                {
                    for n in a..=b {
                        if !out.contains(&n) {
                            out.push(n);
                        }
                    }
                }
            } else if let Ok(n) = part.parse::<u32>()
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
    }
    out
}

/// What is inside `[...]` that holds only digits, commas, dashes and spaces.
fn brackets(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let after = &rest[a + 1..];
        let Some(b) = after.find(']') else { break };
        let inner = &after[..b];
        if !inner.is_empty()
            && inner
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | '–' | ' '))
        {
            out.push(inner);
        }
        rest = &after[b + 1..];
    }
    out
}

/// The answer without its cite marks.
#[must_use]
pub fn without_cites(answer: &str) -> String {
    let mut s = answer.to_string();
    for inner in brackets(answer) {
        s = s.replace(&format!("[{inner}]"), "");
    }
    crate::squash(&s.replace(" .", ".").replace(" ,", ","))
}
