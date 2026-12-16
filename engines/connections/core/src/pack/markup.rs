//! Wikitext markup: what is taken out of a page before it is cut, and how a prose line becomes
//! plain text with its links.

/// Marks a formula in the cleaned text: `\u{E000}<index>\u{E001}`.
pub(crate) const FORMULA_OPEN: char = '\u{E000}';
/// Ends a formula mark.
pub(crate) const FORMULA_CLOSE: char = '\u{E001}';

/// The page with comments, references, code, templates and tables taken out, and every
/// `<math>` formula replaced by a mark; the formulas in the order they were met.
pub(crate) fn clean(text: &str) -> (String, Vec<String>) {
    let text = drop_between(text, "<!--", "-->");
    let (text, formulas) = take_math(&text);
    let text = drop_refs(&text);
    let mut text = text;
    for tag in [
        "syntaxhighlight",
        "source",
        "pre",
        "gallery",
        "timeline",
        "score",
        "nowiki",
    ] {
        text = drop_element(&text, tag);
    }
    let text = templates(&text);
    let text = tables(&text);
    (text, formulas)
}

/// Text with every `open … close` taken out (an unclosed `open` takes the rest).
fn drop_between(text: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(open) {
        out.push_str(&rest[..i]);
        match rest[i + open.len()..].find(close) {
            Some(j) => rest = &rest[i + open.len() + j + close.len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Byte index of the first case-insensitive `needle` in `hay` at or after `from`.
fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let h = hay.as_bytes();
    let n = needle.as_bytes();
    (from..=h.len().checked_sub(n.len())?).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

/// Every `<math …>…</math>` replaced by a mark.
fn take_math(text: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut formulas = Vec::new();
    let mut at = 0;
    while let Some(i) = find_ci(text, "<math", at) {
        let Some(gt) = text[i..].find('>').map(|g| i + g) else {
            break;
        };
        out.push_str(&text[at..i]);
        if text[..gt].ends_with('/') {
            at = gt + 1;
            continue;
        }
        let end = find_ci(text, "</math>", gt).unwrap_or(text.len());
        let latex = text[gt + 1..end].trim().to_owned();
        out.push(FORMULA_OPEN);
        out.push_str(&formulas.len().to_string());
        out.push(FORMULA_CLOSE);
        formulas.push(latex);
        at = (end + "</math>".len()).min(text.len());
    }
    out.push_str(&text[at.min(text.len())..]);
    (out, formulas)
}

/// `<ref>…</ref>`, `<ref name=…>…</ref>` and `<ref … />` taken out.
fn drop_refs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(i) = find_ci(text, "<ref", at) {
        out.push_str(&text[at..i]);
        let Some(gt) = text[i..].find('>').map(|g| i + g) else {
            return out;
        };
        if text[..gt].ends_with('/') {
            at = gt + 1;
            continue;
        }
        at = find_ci(text, "</ref>", gt).map_or(text.len(), |e| e + "</ref>".len());
    }
    out.push_str(&text[at..]);
    out
}

/// `<tag …>…</tag>` taken out.
fn drop_element(text: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(i) = find_ci(text, &open, at) {
        out.push_str(&text[at..i]);
        at = find_ci(text, &close, i).map_or(text.len(), |e| e + close.len());
    }
    out.push_str(&text[at..]);
    out
}

/// Templates taken out, nested ones too; `{{mvar|x}}`, `{{math|…}}` and `{{nowrap|…}}` keep
/// their text.
fn templates(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let body = &rest[i + 2..];
        let mut depth = 1;
        let mut j = 0;
        let b = body.as_bytes();
        while j < b.len() && depth > 0 {
            if b[j..].starts_with(b"{{") {
                depth += 1;
                j += 2;
            } else if b[j..].starts_with(b"}}") {
                depth -= 1;
                j += 2;
            } else {
                j += 1;
            }
        }
        let inner = if depth == 0 { &body[..j - 2] } else { body };
        out.push_str(&kept_template(inner));
        rest = if depth == 0 { &body[j..] } else { "" };
    }
    out.push_str(rest);
    out
}

/// What an inline template leaves in the text.
fn kept_template(inner: &str) -> String {
    let (name, args) = inner.split_once('|').unwrap_or((inner, ""));
    match name.trim().to_lowercase().as_str() {
        "mvar" | "math" | "nowrap" | "var" | "tmath" => templates(args),
        _ => String::new(),
    }
}

/// Tables (`{| … |}`, nested ones too) taken out.
fn tables(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0_usize;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("{|") {
            depth += 1;
            continue;
        }
        if depth > 0 {
            if t.starts_with("|}") {
                depth -= 1;
            }
            continue;
        }
        out.push_str(line);
    }
    out
}

/// A link in a line: where its text is in the plain text, and its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    /// Title linked to, first letter upper case, no `#section`.
    pub to: String,
    /// Byte range of its text in the plain text.
    pub at: std::ops::Range<usize>,
}

/// A prose line as plain text, with its links and the formulas it holds (by index).
pub(crate) fn plain(line: &str, formulas: &[String]) -> (String, Vec<Link>, Vec<usize>) {
    let mut out = String::with_capacity(line.len());
    let mut links = Vec::new();
    let mut used = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(body) = rest.strip_prefix("[[") {
            let Some(end) = body.find("]]") else {
                rest = body;
                continue;
            };
            let inner = &body[..end];
            rest = &body[end + 2..];
            let (target, label) = inner.split_once('|').unwrap_or((inner, inner));
            if target.contains(':') && !target.starts_with(':') {
                continue; // File:, Category:, other languages
            }
            let target = target.trim_start_matches(':');
            let start = out.len();
            out.push_str(&strip_quotes(label));
            // A link's trailing letters belong to its text: [[matrix]]es.
            let tail: usize = rest
                .char_indices()
                .find(|(_, c)| !c.is_alphabetic())
                .map_or(rest.len(), |(i, _)| i);
            out.push_str(&rest[..tail]);
            rest = &rest[tail..];
            let to = title(target.split('#').next().unwrap_or(target));
            if !to.is_empty() {
                links.push(Link {
                    to,
                    at: start..out.len(),
                });
            }
        } else if let Some(body) = rest.strip_prefix('[') {
            if let Some(end) = body.find(']').filter(|_| body.starts_with("http")) {
                if let Some((_, label)) = body[..end].split_once(' ') {
                    out.push_str(label);
                }
                rest = &body[end + 1..];
            } else {
                out.push('[');
                rest = body;
            }
        } else if let Some(body) = rest.strip_prefix(FORMULA_OPEN) {
            let end = body.find(FORMULA_CLOSE).unwrap_or(body.len());
            if let Ok(i) = body[..end].parse::<usize>() {
                used.push(i);
                if let Some(f) = formulas.get(i) {
                    out.push_str(f);
                }
            }
            rest = body.get(end + FORMULA_CLOSE.len_utf8()..).unwrap_or("");
        } else if rest.starts_with('<') {
            // An HTML tag: its words stay, the tag goes.
            let end = rest.find('>').map_or(rest.len(), |e| e + 1);
            rest = &rest[end..];
        } else if let Some(body) = rest.strip_prefix('&') {
            let end = body.find(';').filter(|&e| e <= 8);
            if let Some(e) = end {
                out.push_str(entity(&body[..e]));
                rest = &body[e + 1..];
            } else {
                out.push('&');
                rest = body;
            }
        } else {
            // Up to the next mark, or the end; a mark that was not taken above is one character.
            let next = match rest.find(['[', '<', '&', FORMULA_OPEN]) {
                Some(0) => rest.chars().next().map_or(rest.len(), char::len_utf8),
                Some(n) => n,
                None => rest.len(),
            };
            out.push_str(&strip_quotes(&rest[..next]));
            rest = &rest[next..];
        }
    }
    let text = squeeze(&out);
    // Squeezing moves offsets: find each link's text again, in order.
    let mut from = 0;
    let links = links
        .into_iter()
        .filter_map(|l| {
            let words = squeeze(&out[l.at.clone()]);
            let i = text[from..].find(&words)? + from;
            from = i + words.len();
            Some(Link {
                to: l.to,
                at: i..from,
            })
        })
        .collect();
    (text, links, used)
}

/// `''` and `'''` taken out.
fn strip_quotes(s: &str) -> String {
    s.replace("'''", "").replace("''", "")
}

/// Runs of white space as one space, trimmed.
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A page title as the source keeps it: spaces for underscores, first letter upper case.
#[must_use]
pub fn title(t: &str) -> String {
    let t = squeeze(&t.replace('_', " "));
    let mut c = t.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The text of a named HTML entity.
fn entity(name: &str) -> &'static str {
    match name {
        "nbsp" | "thinsp" | "ensp" | "emsp" => " ",
        "minus" => "−",
        "ndash" => "–",
        "mdash" => "—",
        "times" => "×",
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        _ => "",
    }
}
