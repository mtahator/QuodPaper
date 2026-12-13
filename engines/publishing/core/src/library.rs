//! The library as a folder of files (plan 2026-12-12 C10): the text files written beside the PDFs.
//! Pure, and the same input always gives the same bytes, so a second export into a Git repository
//! shows only what changed.

use std::fmt::Write as _;

/// One mark of a paper, as written in `highlights/<key>.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// 1-based page.
    pub page: u32,
    /// Top of the mark on the page (page space), for the order.
    pub y: f32,
    /// What it is: highlight, note, ink, ….
    pub kind: String,
    /// The marked text.
    pub text: Option<String>,
    /// The comment.
    pub body: String,
}

/// Where the PDF of a paper is, from the folder root.
#[must_use]
pub fn pdf_path(key: &str) -> String {
    format!("papers/{key}.pdf")
}

/// The notes of a paper with place links (`loc:<page>/<y>[/<id>]`) made into links to its page in
/// the exported PDF, which any Markdown viewer follows.
#[must_use]
pub fn notes_file(text: &str, key: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](loc:") {
        let (head, tail) = rest.split_at(at + 2);
        out.push_str(head);
        let link = &tail[4..];
        let end = link.find(')').unwrap_or(link.len());
        let page = link[..end].split('/').next().unwrap_or("1");
        let page = if page.chars().all(|c| c.is_ascii_digit()) && !page.is_empty() {
            page
        } else {
            "1"
        };
        let _ = write!(out, "../{}#page={page}", pdf_path(key));
        rest = &link[end..];
    }
    out.push_str(rest);
    lf(&out)
}

/// The marks of a paper, by page then place: one line each.
#[must_use]
pub fn highlights_file(title: &str, key: &str, marks: &[Mark]) -> String {
    let mut marks: Vec<&Mark> = marks.iter().collect();
    marks.sort_by(|a, b| a.page.cmp(&b.page).then(a.y.total_cmp(&b.y)));
    let mut out = format!("# {}\n\n", one_line(title));
    for m in marks {
        let _ = write!(
            out,
            "- [p. {}](../{}#page={}) *{}*",
            m.page,
            pdf_path(key),
            m.page,
            m.kind
        );
        if let Some(t) = m.text.as_deref().map(one_line).filter(|t| !t.is_empty()) {
            let _ = write!(out, ": “{t}”");
        }
        let body = one_line(&m.body);
        if !body.is_empty() {
            let _ = write!(out, " — {body}");
        }
        out.push('\n');
    }
    out
}

/// A BibTeX file with each entry pointing at its PDF (`file = {papers/<key>.pdf}`, read by
/// `JabRef`, Zotero and others).
#[must_use]
pub fn bib_with_files(bib: &str, keys: &[String]) -> String {
    let mut out = String::with_capacity(bib.len() + keys.len() * 32);
    for line in lf(bib).split_inclusive('\n') {
        out.push_str(line);
        let head = line.trim_end();
        if let Some(k) = head
            .strip_prefix('@')
            .filter(|h| h.ends_with(','))
            .and_then(|h| h.split_once('{'))
            .map(|(_, k)| k.trim_end_matches(','))
            .filter(|k| keys.iter().any(|x| x == k))
        {
            let _ = writeln!(out, "  file = {{{}}},", pdf_path(k));
        }
    }
    out
}

/// The README of the folder.
#[must_use]
pub fn readme(papers: usize) -> String {
    format!(
        "# Library\n\n{papers} papers, written so they can be read without the app.\n\n\
         - `library.bib`: the references, each with the path of its PDF.\n\
         - `papers/`: the PDFs, with their highlights and notes written in.\n\
         - `notes/`: the notes of each paper, as Markdown.\n\
         - `highlights/`: what was marked in each paper, page by page.\n\n\
         A file is named by the paper's BibTeX key, so exporting again into this folder rewrites the same files.\n"
    )
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_links_in_notes_open_the_exported_pdf() {
        let n = "See [p. 4](loc:4/120) and [p. 9](loc:9/50/a1b2).\r\nPlain [web](https://x.org).";
        assert_eq!(
            notes_file(n, "smith2020deep"),
            "See [p. 4](../papers/smith2020deep.pdf#page=4) and [p. 9](../papers/smith2020deep.pdf#page=9).\nPlain [web](https://x.org)."
        );
    }

    #[test]
    fn highlights_are_listed_by_page_then_place() {
        let m = |page, y: f32, kind: &str, text: Option<&str>, body: &str| Mark {
            page,
            y,
            kind: kind.into(),
            text: text.map(Into::into),
            body: body.into(),
        };
        let f = highlights_file(
            "Deep\nwork",
            "k",
            &[
                m(2, 10.0, "note", None, "Check this"),
                m(1, 300.0, "underline", Some("second"), ""),
                m(1, 20.0, "highlight", Some("first\nline"), "why"),
            ],
        );
        assert_eq!(
            f,
            "# Deep work\n\n\
             - [p. 1](../papers/k.pdf#page=1) *highlight*: “first line” — why\n\
             - [p. 1](../papers/k.pdf#page=1) *underline*: “second”\n\
             - [p. 2](../papers/k.pdf#page=2) *note* — Check this\n"
        );
    }

    #[test]
    fn each_bib_entry_points_at_its_pdf() {
        let bib = "@article{smith2020deep,\n  title = {Deep},\n  year = {2020}\n}\n\n@misc{ref,\n  title = {X}\n}\n";
        let out = bib_with_files(bib, &["smith2020deep".into(), "ref".into()]);
        assert!(out.contains(
            "@article{smith2020deep,\n  file = {papers/smith2020deep.pdf},\n  title = {Deep},"
        ));
        assert!(out.contains("@misc{ref,\n  file = {papers/ref.pdf},\n  title = {X}"));
    }
}
