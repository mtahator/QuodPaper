//! One snapshot per style and per format (plan C1 "Done when"). The expected files are in
//! `tests/snapshots/`; `EP_UPDATE_SNAPSHOTS=1` writes them again after a deliberate change.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;

use ep_publishing_contract::{Format, Item, Kind, Style};
use ep_publishing_core::{cite, export};

fn items() -> Vec<Item> {
    vec![
        Item {
            title: "Fast lithium transport in thin films".into(),
            authors: vec![
                "Smith, John A.".into(),
                "Bob Jones".into(),
                "Núñez, María".into(),
            ],
            year: Some("2021".into()),
            container: Some("Journal of Power Sources".into()),
            volume: Some("512".into()),
            issue: Some("3".into()),
            pages: Some("230-245".into()),
            doi: Some("10.1016/j.jpowsour.2021.230494".into()),
            ..Item::default()
        },
        Item {
            kind: Kind::Book,
            title: "Notes on the Analytical Engine".into(),
            authors: vec!["Ada Lovelace".into()],
            year: Some("1843".into()),
            publisher: Some("Taylor & Francis".into()),
            ..Item::default()
        },
        Item {
            title: "یادگیری عمیق برای متن فارسی".into(),
            authors: vec!["علی رضایی".into(), "مریم احمدی".into()],
            year: Some("1400".into()),
            container: Some("مجله هوش مصنوعی".into()),
            volume: Some("5".into()),
            pages: Some("10-20".into()),
            ..Item::default()
        },
        Item {
            title: "Why do models forget?".into(),
            authors: (1..=8).map(|i| format!("Author{i}, A.")).collect(),
            container: Some("Preprint Server".into()),
            url: Some("https://example.org/p/1".into()),
            ..Item::default()
        },
    ]
}

fn check(name: &str, got: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    if std::env::var_os("EP_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{name} has no snapshot; run with EP_UPDATE_SNAPSHOTS=1"))
        .replace("\r\n", "\n");
    assert_eq!(got.replace("\r\n", "\n"), want, "{name} changed");
}

#[test]
fn every_style_matches_its_snapshot() {
    for (style, name) in [
        (Style::Apa, "apa"),
        (Style::Ieee, "ieee"),
        (Style::Chicago, "chicago"),
        (Style::Acs, "acs"),
        (Style::Vancouver, "vancouver"),
        (Style::Harvard, "harvard"),
        (Style::Mla, "mla"),
    ] {
        let entries = cite(&items(), style);
        let text: Vec<String> = entries
            .iter()
            .map(|e| format!("{}\n{}\n", e.text, e.html))
            .collect();
        check(&format!("{name}.txt"), &text.join("\n"));
    }
}

#[test]
fn every_format_matches_its_snapshot() {
    for (format, name) in [
        (Format::Bibtex, "export.bib"),
        (Format::Ris, "export.ris"),
        (Format::CslJson, "export.json"),
        (Format::EndnoteXml, "export.xml"),
    ] {
        check(name, &export(&items(), format).text);
    }
}

#[test]
fn keys_are_stable_and_told_apart() {
    let mut two = items();
    two.push(two[0].clone());
    let keys = export(&two, Format::Bibtex).keys;
    assert_eq!(
        keys,
        [
            "smith2021fast",
            "lovelace1843notes",
            "ref1400",
            "author1why",
            "smith2021fasta"
        ]
    );
}

#[test]
fn persian_titles_and_names_are_kept_as_written() {
    for style in [Style::Apa, Style::Ieee, Style::Vancouver, Style::Mla] {
        let e = &cite(&items()[2..3], style)[0];
        assert!(
            e.text.contains("یادگیری عمیق برای متن فارسی"),
            "{style:?}: {}",
            e.text
        );
        assert!(e.text.contains("علی رضایی"), "{style:?}: {}", e.text);
    }
}
