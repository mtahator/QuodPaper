//! Ids of published works in one spelling, so that two records of one work meet.

/// A DOI as its registry writes it: lower case, without a resolver address, a `doi:` in front or
/// a stop after it. `None` when what is left is no DOI.
#[must_use]
pub fn doi(raw: &str) -> Option<String> {
    let low = raw.trim().to_lowercase();
    let mut d = low.as_str();
    loop {
        let next = [
            "https://",
            "http://",
            "dx.doi.org/",
            "www.doi.org/",
            "doi.org/",
            "doi:",
            "doi ",
        ]
        .iter()
        .find_map(|p| d.strip_prefix(p))
        .map(str::trim_start);
        match next {
            Some(n) => d = n,
            None => break,
        }
    }
    let d = d.trim_end_matches(['.', ',', ';']).trim_end();
    let (prefix, rest) = d.split_once('/')?;
    let number = prefix.strip_prefix("10.")?;
    let ok = !rest.is_empty()
        && !d.contains(char::is_whitespace)
        && number.starts_with(|c: char| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_digit() || c == '.');
    ok.then(|| d.to_owned())
}

/// An arXiv id without address, file name or version, lower case: `2111.12066`,
/// `solv-int/9901001`. `None` when what is left is no arXiv id.
#[must_use]
pub fn arxiv(raw: &str) -> Option<String> {
    let low = raw.trim().to_lowercase();
    let mut a = low.as_str();
    for part in ["/abs/", "/pdf/", "/html/"] {
        if let Some((_, r)) = a.split_once(part) {
            a = r;
        }
    }
    let a = a.trim_start_matches("arxiv:").trim();
    let a = a.trim_end_matches(".pdf").trim_end_matches('.');
    let a = without_version(a);
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let new = a
        .split_once('.')
        .is_some_and(|(m, n)| m.len() == 4 && digits(m) && (4..=5).contains(&n.len()) && digits(n));
    let old = a.split_once('/').is_some_and(|(set, n)| {
        set.starts_with(|c: char| c.is_ascii_lowercase())
            && set
                .chars()
                .all(|c| c.is_ascii_lowercase() || matches!(c, '-' | '.'))
            && n.len() == 7
            && digits(n)
    });
    (new || old).then(|| a.to_owned())
}

/// The PDF of an address of arXiv that shows a paper's page (`/abs/`, `/html/`), of the same
/// version; `None` for any other address.
#[must_use]
pub fn arxiv_pdf(address: &str) -> Option<String> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    if !matches!(host, "arxiv.org" | "www.arxiv.org" | "export.arxiv.org") {
        return None;
    }
    let id = path
        .strip_prefix("abs/")
        .or_else(|| path.strip_prefix("html/"))?;
    let id = id.split(['?', '#']).next()?.trim_end_matches('/');
    arxiv(id).map(|_| format!("https://arxiv.org/pdf/{id}"))
}

/// `1711.10561v2` → `1711.10561`; a `v` inside a name (`solv-int/…`) is no version.
fn without_version(a: &str) -> &str {
    match a.rsplit_once('v') {
        Some((id, v))
            if !v.is_empty()
                && v.chars().all(|c| c.is_ascii_digit())
                && id.ends_with(|c: char| c.is_ascii_digit()) =>
        {
            id
        }
        _ => a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_doi_has_one_spelling() {
        for d in [
            "10.1000/ABC.1",
            "https://doi.org/10.1000/abc.1",
            "http://doi.org/10.1000/abc.1",
            "https://dx.doi.org/10.1000/abc.1",
            "http://dx.doi.org/10.1000/abc.1",
            "https://www.doi.org/10.1000/abc.1",
            "doi:10.1000/abc.1.",
            "DOI: 10.1000/abc.1",
            "doi.org/10.1000/abc.1",
        ] {
            assert_eq!(doi(d).as_deref(), Some("10.1000/abc.1"), "{d}");
        }
        for d in ["", "10.1000", "10.1000/", "abc/1", "https://example.org/10"] {
            assert_eq!(doi(d), None, "{d}");
        }
    }

    #[test]
    fn one_arxiv_paper_has_one_spelling() {
        for a in [
            "1711.10561",
            "arXiv:1711.10561v2",
            "https://arxiv.org/abs/1711.10561v1",
            "http://arxiv.org/pdf/1711.10561v1.pdf",
        ] {
            assert_eq!(arxiv(a).as_deref(), Some("1711.10561"), "{a}");
        }
        assert_eq!(
            arxiv("solv-int/9901001v3").as_deref(),
            Some("solv-int/9901001")
        );
        assert_eq!(
            arxiv("https://arxiv.org/abs/math.GT/0309136").as_deref(),
            Some("math.gt/0309136")
        );
        for (page, pdf) in [
            ("https://arxiv.org/abs/1711.10561v1", "1711.10561v1"),
            ("http://www.arxiv.org/html/1711.10561?x=1#S2", "1711.10561"),
            ("https://arxiv.org/abs/solv-int/9901001", "solv-int/9901001"),
        ] {
            let pdf = format!("https://arxiv.org/pdf/{pdf}");
            assert_eq!(arxiv_pdf(page), Some(pdf), "{page}");
        }
        for a in [
            "https://arxiv.org/pdf/1711.10561",
            "https://arxiv.org/list/cs/new",
            "https://example.org/abs/1711.10561",
        ] {
            assert_eq!(arxiv_pdf(a), None, "{a}");
        }
        for a in ["", "v2", "1711", "hep-th/1", "10.1000/abc"] {
            assert_eq!(arxiv(a), None, "{a}");
        }
    }
}
