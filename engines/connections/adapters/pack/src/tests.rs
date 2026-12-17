#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use ep_connections_contract::Relation;
use ep_connections_contract::pack::{PackSection, SectionRole, WIKIPEDIA_LICENCE};

use super::*;

fn manifest(dims: u32) -> PackManifest {
    PackManifest {
        format: 0,
        id: "test".into(),
        name: "Test pack".into(),
        version: "0.1.0".into(),
        scope: "three pages".into(),
        pages: 0,
        paragraphs: 0,
        formulas: 0,
        links: 0,
        built_at: "2026-12-16T00:00:00Z".into(),
        source: "hand-written".into(),
        embedder: "fake".into(),
        dims,
        signature_table: 1,
        licence: WIKIPEDIA_LICENCE.into(),
        attribution: "Text from the pages named.".into(),
        files: BTreeMap::new(),
    }
}

fn page(title: &str) -> PackPage {
    PackPage {
        title: title.into(),
        page_id: 1,
        revision: 2,
        url: format!("https://example.org/{title}"),
        wikidata: None,
        sections: vec![PackSection {
            title: String::new(),
            level: 1,
            role: SectionRole::Lead,
            kept: true,
        }],
        redirects: vec![],
        aliases: vec!["Another name".into()],
        reason: "test".into(),
    }
}

fn paragraph(page: u32, text: &str) -> PackParagraph {
    PackParagraph {
        page,
        section: 0,
        order: 0,
        text: text.into(),
    }
}

fn content() -> PackContent {
    PackContent {
        pages: vec![page("A"), page("B")],
        paragraphs: vec![
            paragraph(0, "a one"),
            paragraph(0, "a two"),
            paragraph(1, "b one"),
        ],
        // Not unit length: the writer scales them.
        vectors: vec![3.0, 0.0, 0.0, 0.0, 2.0, 2.0, 0.0, 0.0, 5.0],
        formulas: vec![PackFormula {
            page: 1,
            section: 0,
            latex: r"\nabla^2 u = 0".into(),
            normal: Some("Lap(f) = 0".into()),
            hash: Some("5f34f06a471cfd14".into()),
            family: Some("Laplace".into()),
        }],
        links: vec![PackLink {
            from: 1,
            to: "A".into(),
            to_page: Some(0),
            relation: Some(Relation::SpecialCaseOf),
            sentence: Some("It is a special case of A.".into()),
        }],
    }
}

#[test]
fn a_written_pack_opens_with_the_same_records() {
    let d = tempfile::tempdir().unwrap();
    let written = write(d.path(), manifest(3), &content()).unwrap();
    assert_eq!(
        (written.format, written.pages, written.paragraphs),
        (PACK_FORMAT, 2, 3)
    );
    assert_eq!((written.formulas, written.links), (1, 1));
    assert_eq!(written.files.len(), PACK_FILES.len());

    let pack = Pack::open(d.path()).unwrap();
    assert_eq!(pack.manifest, written);
    let c = content();
    assert_eq!(
        (pack.pages.clone(), pack.paragraphs.clone()),
        (c.pages, c.paragraphs)
    );
    assert_eq!(
        (pack.formulas.clone(), pack.links.clone()),
        (c.formulas, c.links)
    );
    assert_eq!(pack.dims(), 3);
    // Unit length, at f16 precision.
    let v = pack.vector(1).unwrap();
    assert!(
        (v[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3,
        "{v:?}"
    );
    assert!(pack.vector(3).is_none());
}

#[test]
fn the_nearest_paragraphs_come_first() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), manifest(3), &content()).unwrap();
    let pack = Pack::open(d.path()).unwrap();
    let near = pack.nearest(&[0.0, 1.0, 0.9], 2);
    assert_eq!(near.iter().map(|n| n.0).collect::<Vec<_>>(), [1, 2]);
    assert!(near[0].1 > near[1].1);
    // Each paragraph is its own nearest.
    for i in 0..3 {
        assert_eq!(pack.nearest(&pack.vector(i).unwrap(), 1)[0].0, i);
    }
    assert!(pack.nearest(&[1.0, 0.0], 2).is_empty(), "wrong length");
    assert!(pack.nearest(&[0.0, 0.0, 0.0], 2).is_empty(), "no direction");
}

#[test]
fn a_changed_byte_or_a_missing_file_is_refused() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), manifest(3), &content()).unwrap();
    let path = d.path().join("paragraphs.jsonl");
    let mut bytes = fs::read(&path).unwrap();
    bytes[10] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(matches!(Pack::open(d.path()), Err(PackError::Hash(f)) if f == "paragraphs.jsonl"));

    write(d.path(), manifest(3), &content()).unwrap();
    fs::remove_file(d.path().join("links.jsonl")).unwrap();
    assert!(matches!(Pack::open(d.path()), Err(PackError::Io { .. })));

    let e = Pack::open(&d.path().join("nowhere")).unwrap_err();
    assert!(e.to_string().contains("manifest.toml"));
}

#[test]
fn content_that_does_not_hang_together_is_not_written() {
    let d = tempfile::tempdir().unwrap();
    let mut c = content();
    c.vectors.pop();
    assert!(matches!(
        write(d.path(), manifest(3), &c),
        Err(PackError::Format(_))
    ));
    let mut c = content();
    c.paragraphs[0].page = 9;
    assert!(matches!(
        write(d.path(), manifest(3), &c),
        Err(PackError::Format(_))
    ));
    assert!(matches!(
        write(d.path(), manifest(0), &content()),
        Err(PackError::Format(_))
    ));
    assert!(!d.path().join("manifest.toml").exists());
}

#[test]
fn a_newer_format_is_refused() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), manifest(3), &content()).unwrap();
    let path = d.path().join("manifest.toml");
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("format = 1", "format = 99");
    fs::write(&path, text).unwrap();
    let e = Pack::open(d.path()).unwrap_err();
    assert!(e.to_string().contains("pack format 99"), "{e}");
}

#[test]
fn the_library_installs_lists_reads_and_removes_packs() {
    use ep_connections_core::ports::PackShelf;
    let built = tempfile::tempdir().unwrap();
    write(built.path(), manifest(3), &content()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let lib = crate::Library::new(root.path().join("packs"));
    assert!(lib.packs().unwrap().is_empty(), "no folder yet: no packs");
    let info = lib.install(built.path().to_str().unwrap()).unwrap();
    assert_eq!(
        (info.id.as_str(), info.pages, info.paragraphs),
        ("test", 2, 3)
    );
    assert!(info.bytes > 0);
    assert_eq!(lib.packs().unwrap(), vec![info.clone()]);
    assert_eq!(lib.pages("test").unwrap().len(), 2);
    assert_eq!(lib.links("test").unwrap().len(), 1);
    assert_eq!(lib.embedder("test").unwrap().as_deref(), Some("fake"));
    let near = lib.nearest("test", &[0.0, 1.0, 0.9], 1).unwrap();
    assert_eq!(near[0].0, 1);
    assert_eq!(
        lib.paragraph("test", 1).unwrap(),
        Some(content().paragraphs[1].clone())
    );
    assert!(
        lib.nearest("test", &[1.0], 1).is_err(),
        "wrong length is an error"
    );
    // Installing again replaces it.
    assert_eq!(
        lib.install(built.path().to_str().unwrap()).unwrap().id,
        "test"
    );
    lib.remove("test").unwrap();
    assert_eq!(
        lib.packs().unwrap(),
        [] as [ep_connections_contract::PackInfo; 0]
    );
    assert!(lib.remove("test").is_err());
    assert!(lib.pages("../x").is_err(), "an id is never a path");
}

#[test]
fn the_library_refuses_a_changed_pack() {
    use ep_connections_core::ports::PackShelf;
    let built = tempfile::tempdir().unwrap();
    write(built.path(), manifest(3), &content()).unwrap();
    let mut b = std::fs::read(built.path().join("pages.jsonl")).unwrap();
    b[3] ^= 1;
    std::fs::write(built.path().join("pages.jsonl"), b).unwrap();
    let root = tempfile::tempdir().unwrap();
    let lib = crate::Library::new(root.path());
    assert!(lib.install(built.path().to_str().unwrap()).is_err());
    assert!(lib.packs().unwrap().is_empty(), "nothing is left behind");
}
