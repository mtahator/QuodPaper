//! What came from a web address: a PDF, or a page that names the PDF of the paper it is about.

/// Whether a file begins as a PDF does (its header stands in the first 1024 bytes).
#[must_use]
pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(1024)]
        .windows(5)
        .any(|w| w == b"%PDF-")
}

/// The PDF a paper's web page names in its `citation_pdf_url`, the mark journals and archives put
/// there for programs. `address` is the page's own, for a link without a host.
#[must_use]
pub fn pdf_of(html: &str, address: &str) -> Option<String> {
    // Lower case of ASCII only: the places stay the same.
    let low = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = low[from..].find("<meta") {
        let start = from + at;
        let end = low[start..].find('>').map_or(low.len(), |e| start + e);
        let tag = &html[start..end];
        if attribute(tag, "name").is_some_and(|n| n.eq_ignore_ascii_case("citation_pdf_url")) {
            return absolute(&attribute(tag, "content")?.replace("&amp;", "&"), address);
        }
        from = end;
    }
    None
}

/// The value of a tag's attribute, in single or double quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = low[from..].find(name) {
        let start = from + at;
        from = start + name.len();
        if !low[..start].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let Some(value) = tag[from..].trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        return value[1..].split_once(quote).map(|(v, _)| v.trim());
    }
    None
}

/// A link of a page as a whole address of the web.
#[must_use]
pub fn absolute(link: &str, page: &str) -> Option<String> {
    let web = |u: &str| u.starts_with("https://") || u.starts_with("http://");
    if link.is_empty() || link.contains(char::is_whitespace) {
        return None;
    }
    if web(link) {
        return Some(link.to_string());
    }
    let (scheme, rest) = page.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let whole = if link.starts_with("//") {
        format!("{scheme}:{link}")
    } else if link.starts_with('/') {
        format!("{scheme}://{host}{link}")
    } else if link.split(['/', '?', '#']).next()?.contains(':') {
        // Another scheme than the web's.
        return None;
    } else {
        // Beside the page.
        let path = rest.split(['?', '#']).next()?;
        let folder = path.rsplit_once('/').map_or(path, |(f, _)| f);
        format!("{scheme}://{folder}/{link}")
    };
    web(&whole).then_some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_is_known_by_its_header() {
        assert!(is_pdf(b"%PDF-1.7\n"));
        assert!(is_pdf(b"\xef\xbb\xbf\n%PDF-1.4"));
        assert!(!is_pdf(b"<!DOCTYPE html><html>"));
        assert!(!is_pdf(b""));
    }

    #[test]
    fn a_page_names_its_pdf() {
        let page = "https://journal.org/article/1?x=2";
        let names = |meta: &str| pdf_of(&format!("<html><head><meta charset='utf-8'>{meta}"), page);
        for (meta, pdf) in [
            (
                r#"<meta name="citation_pdf_url" content="https://arxiv.org/pdf/1706.03762" />"#,
                "https://arxiv.org/pdf/1706.03762",
            ),
            (
                "<META content='/file?id=1&amp;type=pdf' NAME='citation_pdf_url'>",
                "https://journal.org/file?id=1&type=pdf",
            ),
            (
                r#"<meta name="citation_pdf_url" content="//cdn.journal.org/1.pdf">"#,
                "https://cdn.journal.org/1.pdf",
            ),
            (
                r#"<meta name="citation_pdf_url" content="1.pdf">"#,
                "https://journal.org/article/1.pdf",
            ),
        ] {
            assert_eq!(names(meta).as_deref(), Some(pdf), "{meta}");
        }
        for meta in [
            "",
            r#"<meta name="citation_title" content="A paper">"#,
            r#"<meta name="citation_pdf_url" content="">"#,
            r#"<meta name="citation_pdf_url" content="file:///c:/a.pdf">"#,
            r#"<meta name="citation_pdf_url" content=x"#,
            "<meta name=\"citation_pdf_url\" content=\"\u{e9}",
        ] {
            assert_eq!(names(meta), None, "{meta}");
        }
    }
}
