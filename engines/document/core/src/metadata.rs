//! Cleaning metadata read from a PDF (P1.M1.WSP.3).
//!
//! PDF Info fields are often junk ("Microsoft Word - draft3.docx", "untitled", a LaTeX file
//! name). These rules keep what looks real and drop the rest; a missing value is better than a
//! wrong one, because later stages (`PDFium` first-page text in M2, references in M6) fill gaps.

use ep_document_contract::PdfMetadata;

/// Raw values as found in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawMetadata {
    /// `/Title`.
    pub title: Option<String>,
    /// `/Author`.
    pub author: Option<String>,
    /// `/Subject`.
    pub subject: Option<String>,
    /// `/Keywords`.
    pub keywords: Option<String>,
    /// Custom Info keys and values (e.g. `doi`, `arXivID`).
    pub custom: Vec<(String, String)>,
    /// Page count.
    pub pages: u32,
    /// Declares encryption.
    pub encrypted: bool,
}

fn tidy(s: &str) -> String {
    ep_text::squash(
        &s.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect::<String>(),
    )
}

/// A title worth showing, or `None`.
#[must_use]
pub fn clean_title(raw: &str) -> Option<String> {
    let t = tidy(raw);
    let lower = t.to_lowercase();
    let junk_prefix = [
        "microsoft word - ",
        "microsoft powerpoint - ",
        "untitled",
        "title",
        "document",
        "slide 1",
        "doi:",
        "arxiv:",
        "overleaf example",
        "latex template",
        "the text should be",
        "paper title",
        "manuscript",
    ];
    let junk_suffix = [
        ".pdf", ".doc", ".docx", ".tex", ".dvi", ".ps", ".indd", ".rtf", ".odt",
    ];
    let too_short = t.chars().filter(|c| c.is_alphabetic()).count() < 4;
    let looks_like_id = !t.contains(' ') && t.chars().any(|c| c.is_ascii_digit());
    // The heading of a page inside, left in the field by the program that made the file.
    let heading = ["contents", "table of contents", "abstract", "introduction"];
    if t.is_empty()
        || too_short
        || heading.contains(&lower.as_str())
        || looks_like_id
        || junk_prefix.iter().any(|p| lower.starts_with(p))
        || junk_suffix.iter().any(|s| lower.ends_with(s))
    {
        return None;
    }
    Some(t)
}

/// Authors in order. Splits on `;`, ` and `, `&`, and on commas between full names (but not
/// "Surname, Initials").
#[must_use]
pub fn split_authors(raw: &str) -> Vec<String> {
    let t = tidy(raw);
    let lower = t.to_lowercase();
    if t.is_empty() || ["unknown", "anonymous", "user", "admin", "author"].contains(&lower.as_str())
    {
        return vec![];
    }
    let mut parts: Vec<String> = vec![t.clone()];
    for sep in [";", " and ", " & ", " AND "] {
        parts = parts
            .iter()
            .flat_map(|p| p.split(sep).map(str::to_string))
            .collect();
    }
    // Commas: split only when every piece is a full name ("Ada Lovelace, Alan Turing"), not
    // "Lovelace, A." which is one person.
    parts = parts
        .into_iter()
        .flat_map(|p| {
            let pieces: Vec<&str> = p
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let full_names = pieces.len() > 1
                && pieces
                    .iter()
                    .all(|s| s.split_whitespace().count() >= 2 && !s.ends_with('.'));
            if full_names {
                pieces.into_iter().map(str::to_string).collect()
            } else {
                vec![p]
            }
        })
        .collect();
    parts
        .into_iter()
        .map(|p| tidy(&p))
        .filter(|p| p.chars().any(char::is_alphabetic))
        .collect()
}

/// The first DOI in `text`, in its one spelling (`ep_text::ids::doi`).
#[must_use]
pub fn find_doi(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let mut start = 0;
    while let Some(off) = lower[start..].find("10.") {
        let i = start + off;
        start = i + 3;
        // "10." must not be the tail of a longer number.
        if i > 0 && bytes[i - 1].is_ascii_digit() {
            continue;
        }
        let rest = &lower[i + 3..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(4..=9).contains(&digits) || rest.as_bytes().get(digits) != Some(&b'/') {
            continue;
        }
        let suffix: String = rest[digits + 1..]
            .chars()
            .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '<' | '>' | '{' | '}'))
            .collect();
        let mut suffix = suffix.as_str();
        // Drop trailing punctuation; a `)` only when it closes nothing inside the DOI.
        loop {
            let unbalanced = |s: &str| s.matches(')').count() > s.matches('(').count();
            match suffix.chars().last() {
                Some('.' | ',' | ';' | ']' | ':') => suffix = &suffix[..suffix.len() - 1],
                Some(')') if unbalanced(suffix) => suffix = &suffix[..suffix.len() - 1],
                _ => break,
            }
        }
        if let Some(doi) = ep_text::ids::doi(&format!("10.{}/{}", &rest[..digits], suffix)) {
            return Some(doi);
        }
    }
    None
}

/// The arXiv id in `text` ("arXiv:1711.10561v1 [cs.AI]" → "1711.10561"; "arXiv:hep-th/9901001"
/// → "hep-th/9901001"), without its version.
#[must_use]
pub fn find_arxiv(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let mut from = 0;
    while let Some(off) = lower[from..].find("arxiv:") {
        let at = from + off + "arxiv:".len();
        from = at;
        let rest = lower[at..].trim_start();
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '-'))
            .collect();
        if let Some(id) = ep_text::ids::arxiv(&id) {
            return Some(id);
        }
    }
    None
}

/// A line of the first page, for the title.
#[derive(Clone, Debug, PartialEq)]
pub struct FirstLine {
    /// Its text.
    pub text: String,
    /// The height of its letters (the median of their boxes).
    pub height: f32,
    /// Its top and bottom.
    pub top: f32,
    /// Bottom edge.
    pub bottom: f32,
}

/// The lines of a page with the height of their letters.
#[must_use]
pub fn first_lines(pt: &ep_document_contract::PageText) -> Vec<FirstLine> {
    let chars: Vec<char> = pt.text.chars().collect();
    pt.lines
        .iter()
        .filter_map(|l| {
            let (a, b) = (l.start as usize, (l.end as usize).min(chars.len()));
            if a >= b {
                return None;
            }
            let mut hs: Vec<f32> = (a..b)
                .filter(|&i| chars[i].is_alphanumeric())
                .filter_map(|i| pt.boxes.get(i).copied().flatten())
                .map(|r| (r[3] - r[1]).abs())
                .filter(|h| *h > 0.0)
                .collect();
            if hs.is_empty() {
                return None;
            }
            hs.sort_by(f32::total_cmp);
            Some(FirstLine {
                text: chars[a..b].iter().collect::<String>().trim().to_owned(),
                height: hs[hs.len() / 2],
                top: l.rect.y0,
                bottom: l.rect.y1,
            })
        })
        .collect()
}

/// The title of a paper from its first page (design connections §20.6): the largest lines of
/// the page's top half, read together, when they are larger than the text around them and read
/// as a title (two to forty words, not a stamp, a journal line or an address). When no letters are
/// larger, the lines themselves are compared (some fonts give boxes that hug the letters), then
/// the capitals a page begins with.
#[must_use]
pub fn title_from_page_one(lines: &[FirstLine], page_height: f32) -> Option<String> {
    // A line much taller than its letters runs up the margin: arXiv's stamp, in large letters.
    let upright: Vec<FirstLine> = lines
        .iter()
        .filter(|l| l.bottom - l.top <= l.height * 3.0)
        .cloned()
        .collect();
    largest_lines(&upright, page_height)
        .or_else(|| {
            let by_line: Vec<FirstLine> = upright
                .iter()
                .map(|l| FirstLine {
                    height: l.bottom - l.top,
                    ..l.clone()
                })
                .collect();
            largest_lines(&by_line, page_height)
        })
        .or_else(|| capitals_at_the_top(&upright, page_height))
}

/// Lines of a title as one text; a word cut at the end of a line is put together again.
fn joined(parts: &[&str]) -> String {
    let mut out = String::new();
    for p in parts {
        if out.ends_with(['\u{ad}', '\u{2}']) {
            out.pop();
        } else if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(p);
    }
    out
}

fn as_title(parts: &[&str]) -> Option<String> {
    let title = clean_title(&joined(parts))?;
    let words = title.split_whitespace().count();
    (2..=40).contains(&words).then_some(title)
}

/// The capitals a paper begins with, no larger than its text (as `amsart` sets a title), when an
/// abstract follows them or a thesis names itself.
fn capitals_at_the_top(lines: &[FirstLine], page_height: f32) -> Option<String> {
    let capitals = |t: &str| {
        t.chars().filter(|c| c.is_alphabetic()).count() >= 6 && !t.chars().any(char::is_lowercase)
    };
    let mut by_place: Vec<&FirstLine> = lines.iter().collect();
    by_place.sort_by(|a, b| a.top.total_cmp(&b.top));
    let first = by_place.iter().position(|l| capitals(&l.text))?;
    let start = by_place[first];
    // An abstract, or the word a thesis names itself with on its title page.
    let paper_below = by_place[first + 1..].iter().any(|l| {
        let t = l.text.trim().to_lowercase();
        t.starts_with("abstract") || t == "dissertation" || t == "thesis"
    });
    if start.top > page_height * 0.35 || !paper_below {
        return None;
    }
    let mut parts: Vec<&str> = vec![&start.text];
    let mut last = start;
    for &l in &by_place[first + 1..] {
        let same = (l.height - start.height).abs() <= start.height * 0.08;
        if !same || !capitals(&l.text) || l.top - last.bottom > start.height {
            break;
        }
        parts.push(&l.text);
        last = l;
    }
    as_title(&parts).filter(|t| t.split_whitespace().count() >= 4)
}

fn largest_lines(lines: &[FirstLine], page_height: f32) -> Option<String> {
    let skip = |t: &str| {
        let l = t.to_lowercase();
        [
            "arxiv",
            "journal",
            "preprint",
            "doi",
            "vol.",
            "©",
            "http",
            "@",
            "proceedings",
            "submitted",
            "accepted",
            "received",
        ]
        .iter()
        .any(|w| l.contains(w))
    };
    let letters = |t: &str| t.chars().filter(|c| c.is_alphabetic()).count();
    let top: Vec<&FirstLine> = lines
        .iter()
        .filter(|l| l.top < page_height * 0.5 && letters(&l.text) >= 3 && !skip(&l.text))
        .collect();
    let mut all: Vec<f32> = lines.iter().map(|l| l.height).collect();
    if all.is_empty() || top.is_empty() {
        return None;
    }
    all.sort_by(f32::total_cmp);
    let body = all[all.len() / 2];
    let big = top
        .iter()
        .filter(|l| l.text.split_whitespace().count() >= 2 || letters(&l.text) >= 6)
        .map(|l| l.height)
        .fold(0.0f32, f32::max);
    if big < body * 1.15 {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    let mut last: Option<&FirstLine> = None;
    for l in top.iter().copied().filter(|l| l.height >= big * 0.92) {
        if let Some(p) = last
            && l.top - p.bottom > big * 1.5
        {
            break;
        }
        parts.push(&l.text);
        last = Some(l);
    }
    as_title(&parts)
}

fn is_an_author(title: &str, authors: &[String]) -> bool {
    authors.iter().any(|a| a.eq_ignore_ascii_case(title))
}

/// Whether a page prints a title, however it breaks its lines and words.
fn prints(page: &str, title: &str) -> bool {
    let letters = |t: &str| -> String {
        let t = t.chars().filter(|c| c.is_alphanumeric());
        t.flat_map(char::to_lowercase).collect()
    };
    letters(page).contains(&letters(title))
}

/// A title that may be the name of a person ("Jane Q. Example"): two to four capitalised words,
/// or one of the authors. A title can read so too ("Graph Attention Networks"): the page decides.
#[must_use]
pub fn looks_like_a_name(title: &str, authors: &[String]) -> bool {
    if is_an_author(title, authors) {
        return true;
    }
    let words: Vec<&str> = title.split_whitespace().collect();
    let name = |w: &&str| {
        w.chars().next().is_some_and(char::is_uppercase)
            && w.chars()
                .all(|c| c.is_alphabetic() || matches!(c, '.' | '-' | '\'' | '’'))
    };
    (2..=4).contains(&words.len()) && words.iter().all(name)
}

/// Fill what the Info dictionary lacks from the first page (design connections §20.6): the
/// arXiv id from its stamp, the DOI (arXiv's own, `10.48550/arxiv.<id>`, when the page names
/// none), the title from its largest lines.
pub fn fill_from_page_one(
    m: &mut PdfMetadata,
    page: &ep_document_contract::PageText,
    page_height: f32,
) {
    if m.arxiv.is_none() {
        m.arxiv = find_arxiv(&page.text);
    }
    if m.doi.is_none() {
        m.doi = find_doi(&page.text)
            .or_else(|| m.arxiv.as_ref().map(|a| format!("10.48550/arxiv.{a}")));
    }
    // Programs write the author's name into the title: the page knows better. A title the page
    // prints is right, however much it reads like a name.
    let author = |t: &str| is_an_author(t, &m.authors);
    let of_an_author = m.title.as_deref().is_some_and(author);
    let name = of_an_author
        || m.title
            .as_deref()
            .is_some_and(|t| looks_like_a_name(t, &m.authors) && !prints(&page.text, t));
    if m.title.is_none() || name {
        let read = title_from_page_one(&first_lines(page), page_height);
        // Beside a name that no author has, a page whose largest words are a name says no more.
        let better = read
            .filter(|t| !name || !author(t) && (of_an_author || !looks_like_a_name(t, &m.authors)));
        m.title = better.or_else(|| m.title.take());
    }
}

/// Clean raw metadata into the contract's form.
#[must_use]
pub fn clean(raw: &RawMetadata) -> PdfMetadata {
    let doi_keys = ["doi", "prism:doi", "dc:identifier", "identifier"];
    let doi = raw
        .custom
        .iter()
        .filter(|(k, _)| doi_keys.contains(&k.to_lowercase().as_str()))
        .find_map(|(_, v)| find_doi(v))
        .or_else(|| {
            [&raw.subject, &raw.keywords, &raw.title]
                .into_iter()
                .flatten()
                .find_map(|s| find_doi(s))
        });
    PdfMetadata {
        title: raw.title.as_deref().and_then(clean_title),
        authors: raw.author.as_deref().map(split_authors).unwrap_or_default(),
        doi,
        pages: raw.pages,
        subject: raw.subject.as_deref().map(tidy).filter(|s| !s.is_empty()),
        encrypted: raw.encrypted,
        arxiv: raw
            .custom
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("arxivid"))
            .and_then(|(_, v)| find_arxiv(&format!("arXiv:{v}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(
            clean_title("  Attention Is\nAll You Need "),
            Some("Attention Is All You Need".into())
        );
        for junk in [
            "Microsoft Word - final.docx",
            "Overleaf Example",
            "untitled",
            "main.tex",
            "paper.pdf",
            "2106.03711",
            "",
            "ab",
        ] {
            assert_eq!(clean_title(junk), None, "{junk}");
        }
        assert_eq!(
            clean_title("شبکه عصبی مصنوعی"),
            Some("شبکه عصبی مصنوعی".into())
        );
    }

    #[test]
    fn authors() {
        assert_eq!(
            split_authors("Ada Lovelace; Alan Turing"),
            ["Ada Lovelace", "Alan Turing"]
        );
        assert_eq!(
            split_authors("Ada Lovelace, Alan Turing and Grace Hopper"),
            ["Ada Lovelace", "Alan Turing", "Grace Hopper"]
        );
        assert_eq!(split_authors("Lovelace, A."), ["Lovelace, A."]);
        assert_eq!(split_authors("Unknown"), Vec::<String>::new());
    }

    #[test]
    fn dois() {
        assert_eq!(
            find_doi("doi:10.1371/journal.pone.0232683."),
            Some("10.1371/journal.pone.0232683".into())
        );
        assert_eq!(
            find_doi("https://doi.org/10.48550/arXiv.2106.03711"),
            Some("10.48550/arxiv.2106.03711".into())
        );
        assert_eq!(find_doi("version 210.1234/x"), None);
        assert_eq!(find_doi("10.12/x"), None);
        assert_eq!(
            find_doi("[see 10.1016/0021-9991(79)90145-1]."),
            Some("10.1016/0021-9991(79)90145-1".into())
        );
        assert_eq!(
            find_doi("(Smith 2020, 10.1000/abc)."),
            Some("10.1000/abc".into())
        );
    }

    #[test]
    fn doi_from_custom_key_wins() {
        let raw = RawMetadata {
            subject: Some("see 10.1000/other".into()),
            custom: vec![("DOI".into(), "10.5555/right".into())],
            pages: 3,
            ..RawMetadata::default()
        };
        assert_eq!(clean(&raw).doi.as_deref(), Some("10.5555/right"));
    }

    fn line(text: &str, height: f32, top: f32) -> FirstLine {
        FirstLine {
            text: text.into(),
            height,
            top,
            bottom: top + height,
        }
    }

    #[test]
    fn the_arxiv_stamp_gives_the_id_without_its_version() {
        assert_eq!(
            find_arxiv("arXiv:1711.10561v1 [cs.AI] 28 Nov 2017").as_deref(),
            Some("1711.10561")
        );
        assert_eq!(
            find_arxiv("see arXiv: 2010.08895").as_deref(),
            Some("2010.08895")
        );
        assert_eq!(
            find_arxiv("arXiv:hep-th/9901001v2").as_deref(),
            Some("hep-th/9901001")
        );
        assert_eq!(find_arxiv("arXiv: a preprint"), None);
    }

    #[test]
    fn the_title_is_the_largest_lines_of_the_top_of_page_one() {
        let lines = [
            line("arXiv:1711.10561v1 [cs.AI] 28 Nov 2017", 20.0, 200.0),
            line(
                "Physics Informed Deep Learning (Part I): Data-driven",
                14.3,
                90.0,
            ),
            line(
                "Solutions of Nonlinear Partial Differential Equations",
                14.3,
                108.0,
            ),
            line(
                "Maziar Raissi, Paris Perdikaris, George Em Karniadakis",
                10.0,
                140.0,
            ),
            line(
                "Division of Applied Mathematics, Brown University",
                9.0,
                155.0,
            ),
            line("We introduce physics informed neural networks", 10.0, 300.0),
            line(
                "that are trained to solve supervised learning tasks",
                10.0,
                312.0,
            ),
            line("while respecting any given law of physics", 10.0, 324.0),
        ];
        assert_eq!(
            title_from_page_one(&lines, 792.0).as_deref(),
            Some(
                "Physics Informed Deep Learning (Part I): Data-driven Solutions of Nonlinear Partial Differential Equations"
            )
        );
        // A page all of one size has no title to find.
        let flat = [
            line("Some text here", 10.0, 90.0),
            line("More text there", 10.0, 102.0),
        ];
        assert_eq!(title_from_page_one(&flat, 792.0), None);
    }

    #[test]
    fn a_stamp_up_the_margin_is_not_the_title() {
        let mut stamp = line("[math.NA]", 14.4, 336.0);
        stamp.bottom = 423.0;
        let lines = [
            stamp,
            line("Mesh-Informed Neural Networks for Opera\u{ad}", 11.5, 125.0),
            line("tors in Finite Element Spaces", 11.5, 140.0),
            line("Nicola Franco, Andrea Manzoni", 8.8, 171.0),
            line("Abstract Thanks to their universal", 8.8, 248.0),
            line("approximation properties and new", 8.8, 260.0),
            line("cient training strategies, networks", 8.8, 272.0),
        ];
        assert_eq!(
            title_from_page_one(&lines, 792.0).as_deref(),
            Some("Mesh-Informed Neural Networks for Operators in Finite Element Spaces")
        );
    }

    #[test]
    fn a_title_in_capitals_may_be_as_large_as_the_text() {
        let mut lines = vec![
            line("ERROR ESTIMATES FOR PHYSICS-INFORMED NEURAL", 8.8, 152.0),
            line("NETWORKS APPROXIMATING THE NAVIER-STOKES", 8.8, 166.0),
            line("EQUATIONS", 8.8, 180.0),
            line("TIM DE RYCK, AMEYA D. JAGTAP", 7.1, 211.0),
            line("Abstract. We prove rigorous bounds", 7.1, 262.0),
            line("Deep learning has been very", 8.8, 363.0),
            line("successfully deployed in a variety", 8.8, 375.0),
            line("of fields including computer vision", 8.8, 386.0),
        ];
        assert_eq!(
            title_from_page_one(&lines, 792.0).as_deref(),
            Some(
                "ERROR ESTIMATES FOR PHYSICS-INFORMED NEURAL NETWORKS APPROXIMATING THE NAVIER-STOKES EQUATIONS"
            )
        );
        // Without an abstract below, capitals may be anything (a running head, a form).
        lines.remove(4);
        assert_eq!(title_from_page_one(&lines, 792.0), None);
    }

    #[test]
    fn a_page_heading_is_no_title() {
        assert_eq!(clean_title("TABLE OF CONTENTS"), None);
        assert_eq!(
            clean_title("Contents of a library").as_deref(),
            Some("Contents of a library")
        );
    }

    #[test]
    fn a_template_sentence_is_no_title() {
        assert_eq!(
            clean_title("The text should be in single-column format"),
            None
        );
    }
}
