//! The free copies of PubMed Central: its website gives papers to browsers alone, and to programs
//! through the open data store it keeps for them (<https://pmc.ncbi.nlm.nih.gov/tools/pmcaws/>).

/// Where that store is.
pub const STORE: &str = "https://pmc-oa-opendata.s3.amazonaws.com/";

/// `PMC123`, from "PMC123", "123" or an address that ends with either.
#[must_use]
pub fn id(text: &str) -> Option<String> {
    let last = text.trim().trim_end_matches('/').rsplit('/').next()?;
    let number = last
        .get(..3)
        .filter(|p| p.eq_ignore_ascii_case("pmc"))
        .map_or(last, |p| &last[p.len()..]);
    let good = (3..=10).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    good.then(|| format!("PMC{number}"))
}

/// The paper an address of PubMed Central or Europe PMC is about.
#[must_use]
pub fn id_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let ours = |h: &str| host == h || host.ends_with(&format!(".{h}"));
    if !ours("ncbi.nlm.nih.gov") && !ours("europepmc.org") {
        return None;
    }
    rest.split(['/', '?', '#', '&', '='])
        .filter(|p| p.get(..3).is_some_and(|b| b.eq_ignore_ascii_case("pmc")))
        .find_map(id)
}

/// The address that lists the files of a paper (`PMC123`) in the store.
#[must_use]
pub fn list(id: &str) -> String {
    format!("{STORE}?list-type=2&prefix={id}.")
}

/// The address of the paper's own PDF, of its newest version, from that list. Files that came with
/// the paper are not it.
#[must_use]
pub fn pdf(list: &str, id: &str) -> Option<String> {
    let version = |key: &str| -> Option<u32> {
        let (folder, file) = key.split_once('/')?;
        let v = folder.strip_prefix(id)?.strip_prefix('.')?;
        (file == format!("{folder}.pdf")).then(|| v.parse().ok())?
    };
    list.split("<Key>")
        .skip(1)
        .filter_map(|k| k.split("</Key>").next())
        .filter_map(|k| Some((version(k)?, k)))
        .max()
        .map(|(_, k)| format!("{STORE}{k}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paper_is_known_by_its_number_or_its_address() {
        for t in [
            "PMC1234567",
            "1234567",
            "pmc1234567",
            "https://www.ncbi.nlm.nih.gov/pmc/articles/1234567",
        ] {
            assert_eq!(id(t).as_deref(), Some("PMC1234567"), "{t}");
        }
        assert_eq!(id("10.1000/x1"), None);
        for (url, there) in [
            (
                "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/pdf/a.pdf",
                true,
            ),
            (
                "https://www.ncbi.nlm.nih.gov/pmc/articles/PMC1234567/",
                true,
            ),
            ("https://europepmc.org/articles/PMC1234567?pdf=render", true),
            (
                "https://europepmc.org/backend/ptpmcrender.fcgi?accid=PMC1234567&blobtype=pdf",
                true,
            ),
            ("https://example.org/articles/PMC1234567", false),
            ("https://notncbi.nlm.nih.gov.example/PMC1234567", false),
            ("https://pubmed.ncbi.nlm.nih.gov/1234567/", false),
        ] {
            assert_eq!(id_of(url).is_some(), there, "{url}");
        }
    }

    #[test]
    fn the_newest_version_s_own_pdf_is_taken() {
        let list = "<R><Key>PMC12345.1/PMC12345.1.pdf</Key><Key>PMC12345.10/PMC12345.10.pdf</Key>\
                    <Key>PMC12345.2/PMC12345.2.pdf</Key><Key>PMC12345.10/extra.pdf</Key></R>";
        assert_eq!(
            pdf(list, "PMC12345"),
            Some(format!("{STORE}PMC12345.10/PMC12345.10.pdf"))
        );
        let none = "<R><Key>PMC12345.1/extra.pdf</Key><Key>PMC12345.1/PMC12345.1.xml</Key></R>";
        assert_eq!(pdf(none, "PMC12345"), None);
        assert_eq!(pdf("<R></R>", "PMC12345"), None);
    }
}
