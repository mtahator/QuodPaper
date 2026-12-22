//! A paper's highlights and notes as a document to write with (P1.M7.PUB.1): Markdown with Pandoc
//! citations (`[@key, p. 4]`) or Typst (`@key[p. 4]`, with `#bibliography`), next to a `.bib` for
//! the paper. Pure: the same input gives the same text.

use std::fmt::Write as _;

use crate::library::Mark;

/// The format written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotesFormat {
    /// Markdown (`.md`), citations for Pandoc.
    Markdown,
    /// Typst (`.typ`).
    Typst,
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text made safe inside Typst markup.
#[must_use]
pub fn typst_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\#*_`$@<>[]~=-+/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn cite(key: &str, page: u32, f: NotesFormat) -> String {
    match f {
        NotesFormat::Markdown => format!("[@{key}, p. {page}]"),
        NotesFormat::Typst => format!("@{key}[p. {page}]"),
    }
}

/// Place links of the notes (`[p. 4](loc:4/120)`) made into citations with their page.
fn cited_notes(text: &str, key: &str, f: NotesFormat) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (mid, mark) in text.match_indices("](loc:") {
        if mid < done {
            continue;
        }
        let link = &text[mid + mark.len()..];
        let Some(end) = link.find(')') else { continue };
        let page = link[..end]
            .split('/')
            .next()
            .and_then(|p| p.parse::<u32>().ok());
        let (Some(open), Some(page)) = (opening(&text[done..mid]), page) else {
            continue;
        };
        out.push_str(&text[done..done + open]);
        out.push_str(&cite(key, page, f));
        done = mid + mark.len() + end + 1;
    }
    out.push_str(&text[done..]);
    out
}

/// Where the `[` stands that a `]` after `before` closes (brackets inside a label stay with it).
fn opening(before: &str) -> Option<usize> {
    let mut inside = 0usize;
    for (i, c) in before.char_indices().rev() {
        match c {
            ']' => inside += 1,
            '[' if inside == 0 => return Some(i),
            '[' => inside -= 1,
            _ => {}
        }
    }
    None
}

/// Markdown notes as Typst: headings, bold, italic; everything else as text.
fn typst_of_markdown(md: &str) -> String {
    let mut out = String::new();
    for line in md.lines() {
        let level = line.chars().take_while(|&c| c == '#').count();
        let (head, body) = if (1..=6).contains(&level) && line[level..].starts_with(' ') {
            ("=".repeat(level) + " ", line[level + 1..].to_string())
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            ("- ".to_string(), item.to_string())
        } else {
            (String::new(), line.to_string())
        };
        out.push_str(&head);
        out.push_str(&inline_typst(&body));
        out.push('\n');
    }
    out
}

/// `**bold**` → `*bold*`, `*italic*` → `_italic_`, `$math$` kept, `@key[p. 4]` kept, the rest escaped.
fn inline_typst(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("**")
            && let Some(end) = r.find("**")
        {
            let _ = write!(out, "*{}*", typst_text(&r[..end]));
            rest = &r[end + 2..];
            continue;
        }
        if let Some(r) = rest.strip_prefix('*')
            && let Some(end) = r.find('*')
        {
            let _ = write!(out, "_{}_", typst_text(&r[..end]));
            rest = &r[end + 1..];
            continue;
        }
        if let Some(r) = rest.strip_prefix('$')
            && let Some(end) = r.find('$')
        {
            let _ = write!(out, "${}$", &r[..end]);
            rest = &r[end + 1..];
            continue;
        }
        if rest.starts_with('@') {
            // A citation made from a place link: `@key[p. 4]`.
            if let Some(end) = rest.find(']') {
                out.push_str(&rest[..=end]);
                rest = &rest[end + 1..];
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push_str(&typst_text(&c.to_string()));
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The document: title, the reference, the highlights by page, then the notes.
#[must_use]
pub fn notes_document(
    title: &str,
    reference: &str,
    key: &str,
    marks: &[Mark],
    notes: &str,
    f: NotesFormat,
) -> String {
    let mut marks: Vec<&Mark> = marks.iter().collect();
    marks.sort_by(|a, b| a.page.cmp(&b.page).then(a.y.total_cmp(&b.y)));
    let (h1, h2) = match f {
        NotesFormat::Markdown => ("# ", "## "),
        NotesFormat::Typst => ("= ", "== "),
    };
    let text = |s: &str| match f {
        NotesFormat::Markdown => one_line(s),
        NotesFormat::Typst => typst_text(&one_line(s)),
    };
    let mut out = format!("{h1}{}\n\n{}\n", text(title), text(reference));
    if !marks.is_empty() {
        let _ = write!(out, "\n{h2}Highlights\n\n");
        for m in marks {
            out.push_str("- ");
            if let Some(t) = m.text.as_deref().filter(|t| !t.trim().is_empty()) {
                let _ = write!(out, "“{}” ", text(t));
            }
            let body = one_line(&m.body);
            if !body.is_empty() {
                let _ = write!(out, "— {} ", text(&body));
            }
            let _ = writeln!(out, "{}", cite(key, m.page, f));
        }
    }
    let notes = cited_notes(&notes.replace("\r\n", "\n"), key, f);
    if !notes.trim().is_empty() {
        let _ = write!(out, "\n{h2}Notes\n\n");
        match f {
            NotesFormat::Markdown => out.push_str(notes.trim_end()),
            NotesFormat::Typst => out.push_str(typst_of_markdown(notes.trim_end()).trim_end()),
        }
        out.push('\n');
    }
    if f == NotesFormat::Typst {
        let _ = write!(out, "\n#bibliography(\"{key}.bib\")\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks() -> Vec<Mark> {
        vec![
            Mark {
                page: 4,
                y: 300.0,
                kind: "note".into(),
                text: None,
                body: "Check the units".into(),
            },
            Mark {
                page: 2,
                y: 90.0,
                kind: "highlight".into(),
                text: Some("swirl  number".into()),
                body: "key idea".into(),
            },
        ]
    }

    #[test]
    fn markdown_notes_cite_their_pages() {
        let d = notes_document(
            "Swirl flames",
            "Smith, A. (2020). Swirl flames. J. Fluids.",
            "smith2020swirl",
            &marks(),
            "# Thoughts\nSee [p. 4](loc:4/120) and **this**.",
            NotesFormat::Markdown,
        );
        assert_eq!(
            d,
            "# Swirl flames\n\nSmith, A. (2020). Swirl flames. J. Fluids.\n\n## Highlights\n\n\
             - “swirl number” — key idea [@smith2020swirl, p. 2]\n\
             - — Check the units [@smith2020swirl, p. 4]\n\n## Notes\n\n\
             # Thoughts\nSee [@smith2020swirl, p. 4] and **this**.\n"
        );
    }

    #[test]
    fn typst_notes_cite_their_pages_and_escape_text() {
        let d = notes_document(
            "Cost #1",
            "Ref.",
            "k",
            &marks()[1..],
            "## Plan\n- **Bold** and *it* with $x_1$ at [p. 2](loc:2/5) for 50% @home",
            NotesFormat::Typst,
        );
        assert_eq!(
            d,
            "= Cost \\#1\n\nRef.\n\n== Highlights\n\n- “swirl number” — key idea @k[p. 2]\n\n== Notes\n\n\
             == Plan\n- *Bold* and _it_ with $x_1$ at @k[p. 2] for 50% \\@home\n\n#bibliography(\"k.bib\")\n"
        );
    }

    #[test]
    fn brackets_before_a_place_link_stay() {
        let n = "See [1] and [2] here, [a link](http://x), then [p. 4](loc:4/120).\n\
                 [ ] open, [p. [5]](loc:5/1) and [bad](loc:x) [p. 6](loc:6/1)";
        assert_eq!(
            cited_notes(n, "k", NotesFormat::Markdown),
            "See [1] and [2] here, [a link](http://x), then [@k, p. 4].\n\
             [ ] open, [@k, p. 5] and [bad](loc:x) [@k, p. 6]"
        );
    }
}
